/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use net::subresource_integrity::{
    Algorithm, SriEntry, get_strongest_metadata, is_response_integrity_valid, parsed_metadata,
};
use net_traits::response::{Response, ResponseBody};
use net_traits::{ResourceFetchTiming, ResourceTimingType};
use servo_url::ServoUrl;

#[test]
fn test_parsed_metadata_without_options() {
    let integrity_metadata = "sha384-Hash1";
    let ref parsed_metadata: SriEntry = parsed_metadata(integrity_metadata)[0];

    assert_eq!(parsed_metadata.algorithm, Algorithm::Sha384);
    assert_eq!(parsed_metadata.val, "Hash1");
    assert!(parsed_metadata.opt.is_none());
}

#[test]
fn test_parsed_metadata_with_options() {
    let integrity_metadata = "sha384-Hash1?opt=23";
    let ref parsed_metadata: SriEntry = parsed_metadata(integrity_metadata)[0];

    assert_eq!(parsed_metadata.algorithm, Algorithm::Sha384);
    assert_eq!(parsed_metadata.val, "Hash1");
    assert!(parsed_metadata.opt.is_some());
}

#[test]
fn test_parsed_metadata_with_malformed_integrity() {
    let integrity_metadata = "Not a valid integrity";
    let ref parsed_metadata_list: Vec<SriEntry> = parsed_metadata(integrity_metadata);

    assert!(parsed_metadata_list.is_empty());
}

#[test]
fn test_get_strongest_metadata_two_same_algorithm() {
    let integrity_metadata = "sha512-Hash1 sha512-Hash2?opt=23";
    let parsed_metadata_list: Vec<SriEntry> = parsed_metadata(integrity_metadata);

    let strong_metadata: Vec<SriEntry> = get_strongest_metadata(parsed_metadata_list);
    assert_eq!(strong_metadata.len(), 2);
    assert_eq!(strong_metadata[0].algorithm, strong_metadata[1].algorithm);
}

#[test]
fn test_get_strongest_metadata_different_algorithm() {
    let integrity_metadata = "sha256-Hash0 sha384-Hash1 sha512-Hash2?opt=23";
    let parsed_metadata_list: Vec<SriEntry> = parsed_metadata(integrity_metadata);

    let strong_metadata: Vec<SriEntry> = get_strongest_metadata(parsed_metadata_list);
    assert_eq!(strong_metadata.len(), 1);
    assert_eq!(strong_metadata[0].algorithm, Algorithm::Sha512);
}

#[test]
fn test_response_integrity_valid() {
    let url: ServoUrl = ServoUrl::parse("http://servo.org").unwrap();
    let response: Response = Response::new(
        url,
        ResourceFetchTiming::new(ResourceTimingType::Navigation),
    );

    let integrity_metadata =
        "sha384-H8BRh8j48O9oYatfu5AZzq6A9RINhZO5H16dQZngK7T62em8MUt1FLm52t+eX6xO";
    let response_body = "alert('Hello, world.');".to_owned().into_bytes();

    *response.body.lock() = ResponseBody::Done(response_body);
    assert!(is_response_integrity_valid(integrity_metadata, &response));
}

#[test]
fn test_response_integrity_invalid() {
    let url: ServoUrl = ServoUrl::parse("http://servo.org").unwrap();
    let response: Response = Response::new(
        url,
        ResourceFetchTiming::new(ResourceTimingType::Navigation),
    );

    let integrity_metadata =
        "sha256-H8BRh8j48O9oYatfu5AZzq6A9RINhZO5H16dQZngK7T62em8MUt1FLm52t+eX6xO";
    let response_body = "alert('Hello, world.');".to_owned().into_bytes();

    *response.body.lock() = ResponseBody::Done(response_body);
    assert!(!is_response_integrity_valid(integrity_metadata, &response));
}

#[test]
fn an_incomplete_body_fails_integrity_instead_of_panicking() {
    let url: ServoUrl = ServoUrl::parse("http://servo.org").unwrap();

    // A matching digest for the body below, so that only the body-not-yet-complete state can
    // make the check fail.
    let integrity_metadata =
        "sha384-H8BRh8j48O9oYatfu5AZzq6A9RINhZO5H16dQZngK7T62em8MUt1FLm52t+eX6xO";
    let response_body = "alert('Hello, world.');".to_owned().into_bytes();

    // Still being received: the digest cannot be computed yet.
    let receiving: Response = Response::new(
        url.clone(),
        ResourceFetchTiming::new(ResourceTimingType::Navigation),
    );
    *receiving.body.lock() = ResponseBody::Receiving(response_body.clone());
    assert!(!is_response_integrity_valid(integrity_metadata, &receiving));

    // Nothing received at all.
    let empty: Response =
        Response::new(url, ResourceFetchTiming::new(ResourceTimingType::Navigation));
    *empty.body.lock() = ResponseBody::Empty;
    assert!(!is_response_integrity_valid(integrity_metadata, &empty));

    // And once the same body is complete, it validates.
    let done: Response = Response::new(
        ServoUrl::parse("http://servo.org").unwrap(),
        ResourceFetchTiming::new(ResourceTimingType::Navigation),
    );
    *done.body.lock() = ResponseBody::Done(response_body);
    assert!(is_response_integrity_valid(integrity_metadata, &done));
}
