/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: unpacks responses with `Content-Encoding: zstd` in Rust. `async-compression` uses
//! the C library for them. It has the same decoder as here too, but only for programs that are
//! built with a special compiler flag.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use mzstd::{
    DecodeOperation, DecoderConfig, DecoderSessionOwned, DecoderStatus, Decompressor, FrameMode,
};
use tokio::io::{AsyncBufRead, AsyncRead, ReadBuf};

enum State {
    /// More input is needed before there is more output.
    Reading,
    /// There is more output than there was room for.
    Full,
    /// The input has ended, the output has not. The reader must not be asked again.
    Ending,
    Done,
}

/// Reads one frame, like the decoders of `async-compression`, and ignores what comes after it.
pub struct ZstdDecoder<R> {
    reader: R,
    session: DecoderSessionOwned,
    state: State,
    /// An error that waits until the bytes before it are read.
    error: Option<io::Error>,
}

impl<R> ZstdDecoder<R> {
    pub fn new(reader: R) -> Self {
        let config = DecoderConfig::DEFAULT.with_frame_mode(FrameMode::Single);
        ZstdDecoder {
            reader,
            session: Decompressor::new(config).into_session(),
            state: State::Reading,
            error: None,
        }
    }
}

impl<R: AsyncBufRead + Unpin> AsyncRead for ZstdDecoder<R> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        output: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if let Some(error) = this.error.take() {
            this.state = State::Done;
            return Poll::Ready(Err(error));
        }
        while output.remaining() > 0 {
            let (input, operation): (&[u8], _) = match this.state {
                State::Done => break,
                State::Full => (&[], DecodeOperation::Process),
                State::Ending => (&[], DecodeOperation::Finish),
                State::Reading => {
                    let input = ready!(Pin::new(&mut this.reader).poll_fill_buf(cx))?;
                    if input.is_empty() {
                        this.state = State::Ending;
                        (input, DecodeOperation::Finish)
                    } else {
                        (input, DecodeOperation::Process)
                    }
                },
            };
            let room = output.initialize_unfilled();
            let (consumed, produced, status) = match this.session.process(input, room, operation) {
                Ok(progress) => (progress.consumed, progress.produced, Ok(progress.status)),
                Err(failure) => (failure.consumed, failure.produced, Err(failure.error)),
            };
            output.advance(produced);
            if consumed > 0 {
                Pin::new(&mut this.reader).consume(consumed);
            }
            match status {
                Ok(DecoderStatus::Finished) => this.state = State::Done,
                Ok(_) if matches!(this.state, State::Ending) => {},
                Ok(DecoderStatus::NeedsOutput) => this.state = State::Full,
                Ok(DecoderStatus::NeedsInput) => this.state = State::Reading,
                Err(error) => {
                    this.state = State::Done;
                    if produced == 0 {
                        return Poll::Ready(Err(error.into()));
                    }
                    this.error = Some(error.into());
                },
            }
            // What is there goes to the page at once.
            if produced > 0 {
                break;
            }
        }
        Poll::Ready(Ok(()))
    }
}
