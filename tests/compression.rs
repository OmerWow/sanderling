//! Checks that compressed pages are unpacked correctly, however their bytes arrive.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::task::Poll;
use std::thread;
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures::StreamExt;
use mzstd::{Compressor, EncoderConfig, Level};
use net::test::ZstdDecoder;
use servo::{
    JSValue, Preferences, ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder,
    WebViewDelegate,
};
use tokio::io::AsyncReadExt;
use tokio_util::io::StreamReader;
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);

/// Text that repeats itself, but not too well, and bytes that cannot be made smaller.
fn content(length: usize) -> Vec<u8> {
    let mut random = 1u32;
    let mut content = Vec::new();
    while content.len() < length {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        if content.len() % 300_000 < 200_000 {
            content.extend(format!("<li class=\"item-{}\">", random % 1000).bytes());
        } else {
            content.extend(random.to_le_bytes());
        }
    }
    content.truncate(length);
    content
}

fn packed(content: &[u8], level: i32) -> Vec<u8> {
    let config = EncoderConfig::new()
        .with_level(Level::try_from(level).unwrap())
        .with_checksum(true);
    Compressor::new(config).unwrap().compress(content).unwrap()
}

fn decoder(
    parts: Vec<io::Result<Bytes>>,
) -> ZstdDecoder<StreamReader<impl futures::Stream<Item = io::Result<Bytes>> + Unpin, Bytes>> {
    ZstdDecoder::new(StreamReader::new(futures::stream::iter(parts)))
}

async fn unpacked(packed: &[u8], part: usize, room: usize) -> io::Result<Vec<u8>> {
    let parts = packed
        .chunks(part)
        .map(|part| Ok(Bytes::copy_from_slice(part)));
    let mut decoder = decoder(parts.collect());
    let mut content = Vec::new();
    let mut buffer = vec![0; room];
    loop {
        match decoder.read(&mut buffer).await? {
            0 => return Ok(content),
            length => content.extend_from_slice(&buffer[..length]),
        }
    }
}

#[tokio::test]
async fn any_sizes_of_parts() {
    for length in [0, 1, 5000, 1_000_000] {
        let content = content(length);
        for level in [1, 3, 19] {
            let packed = packed(&content, level);
            for (part, room) in [(1 << 20, 8192), (16384, 8192), (1000, 7), (1, 8192)] {
                let result = unpacked(&packed, part, room).await.unwrap();
                assert!(result == content, "{length} {level} {part} {room}");
            }
        }
    }
}

#[tokio::test]
async fn broken_ones_are_errors() {
    let content = content(400_000);
    let packed = packed(&content, 3);
    for end in [1, 10, packed.len() / 2, packed.len() - 1] {
        let error = unpacked(&packed[..end], 16384, 8192).await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof, "{end}");
    }
    // The checksum at the end.
    let mut wrong = packed.clone();
    *wrong.last_mut().unwrap() ^= 1;
    let error = unpacked(&wrong, 16384, 8192).await.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(unpacked(b"<!DOCTYPE html>", 16384, 8192).await.is_err());
}

#[tokio::test]
async fn what_follows_is_ignored() {
    let content = content(50_000);
    let mut packed = packed(&content, 3);
    packed.extend(b"something else");
    assert!(unpacked(&packed, 16384, 8192).await.unwrap() == content);
}

#[tokio::test]
async fn errors_of_the_connection_stay() {
    let packed = packed(&content(400_000), 3);
    let parts = vec![
        Ok(Bytes::copy_from_slice(&packed[..packed.len() / 2])),
        Err(io::Error::from(io::ErrorKind::ConnectionReset)),
    ];
    let error = decoder(parts)
        .read_to_end(&mut Vec::new())
        .await
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::ConnectionReset);
}

/// A server that writes a page bit by bit sends each bit as a block of its own.
#[tokio::test]
async fn blocks_arrive_before_the_end() {
    let content = content(300_000);
    let packed = packed(&content, 3);
    let mut parts: VecDeque<_> = [Bytes::copy_from_slice(&packed[..packed.len() - 10])].into();
    // Then the server is silent.
    let stream = futures::stream::poll_fn(move |_| match parts.pop_front() {
        Some(part) => Poll::Ready(Some(io::Result::Ok(part))),
        None => Poll::Pending,
    });
    let mut decoder = ZstdDecoder::new(StreamReader::new(stream.boxed()));
    // The last block has 128 KiB at most.
    let mut start = vec![0; content.len() - (128 << 10)];
    let read = decoder.read_exact(&mut start);
    tokio::time::timeout(std::time::Duration::from_secs(10), read)
        .await
        .expect("all blocks but the last are complete")
        .unwrap();
    assert!(content.starts_with(&start));
}

#[derive(Default)]
struct Page;
impl WebViewDelegate for Page {
    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
    }
}

/// Fails when the browser has closed the connection.
fn answer(mut stream: TcpStream, is_cancelled: &Barrier, is_over: &AtomicBool) -> io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().unwrap_or(Ok(String::new()))?;
    // Longer than a block, and than what the decoder reads at once.
    let padding = "/* padding */".repeat(20_000);
    let (kind, body) = match first.split(' ').nth(1) {
        Some("/") => {
            let page = "<!DOCTYPE html><title>none</title><script src='/good.js'></script>\
                <script src='/broken.js'></script>\
                <script>document.title += ' to the end'</script>\
                <script>addEventListener('load', async () => {\
                    const reader = (await fetch('/late.txt')).body.getReader();\
                    await reader.read();\
                    await reader.cancel();\
                    fetch('/cancelled');\
                })</script>";
            ("text/html", packed(page.as_bytes(), 3))
        }
        Some("/good.js") => {
            let script = format!("{padding}document.title = 'unpacked'");
            ("text/javascript", packed(script.as_bytes(), 3))
        }
        Some("/broken.js") => ("text/javascript", b"document.title = 'not packed'".to_vec()),
        // It only turns out to be broken when the page has cancelled it. That once ended the page.
        Some("/late.txt") => {
            let mut body = packed(&content(400_000), 3);
            let half = body.len() / 2;
            body[half..].fill(0xff);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/plain\r\n\
                 Content-Encoding: zstd\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )?;
            stream.write_all(&body[..half])?;
            is_cancelled.wait();
            stream.write_all(&body[half..])?;
            thread::sleep(Duration::from_millis(500));
            is_over.store(true, Ordering::Relaxed);
            return Ok(());
        }
        Some("/cancelled") => {
            is_cancelled.wait();
            return Ok(());
        }
        _ => return Ok(()),
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {kind}\r\n\
         Content-Encoding: zstd\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

#[test]
fn a_page_with_a_script() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let site = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    let is_cancelled = Arc::new(Barrier::new(2));
    let is_over = Arc::new(AtomicBool::new(false));
    let has_ended = is_over.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let (is_cancelled, is_over) = (is_cancelled.clone(), is_over.clone());
            thread::spawn(move || answer(stream.unwrap(), &is_cancelled, &is_over));
        }
    });
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(800, 600)).unwrap());
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            network_http_proxy_uri: String::new(),
            network_https_proxy_uri: String::new(),
            ..Preferences::default()
        })
        .build();
    let webview = WebViewBuilder::new(&servo, context)
        .delegate(Rc::new(Page))
        .url(site)
        .build();
    let deadline = Instant::now() + TIMEOUT;
    while webview.page_title().as_deref() != Some("unpacked to the end")
        || !has_ended.load(Ordering::Relaxed)
    {
        assert!(Instant::now() < deadline, "{:?}", webview.page_title());
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
    let result = Rc::new(RefCell::new(None));
    let answer = result.clone();
    webview.evaluate_javascript("document.scripts.length", move |value| {
        *answer.borrow_mut() = Some(value);
    });
    while result.borrow().is_none() {
        assert!(Instant::now() < deadline, "the page has ended");
        servo.spin_event_loop();
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(result.take().unwrap().unwrap(), JSValue::Number(4.0));
}
