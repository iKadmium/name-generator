use std::collections::HashSet;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use name_generator::{API_KEY_HEADER, Data, app};
use serde_json::{Value, json};
use tower::ServiceExt;

const KEY: &str = "test-key";

async fn send(body: &str, content_type: &str, api_key: Option<&str>) -> (StatusCode, Value) {
    send_to("/names", body, content_type, api_key).await
}

async fn send_to(
    path: &str,
    body: &str,
    content_type: &str,
    api_key: Option<&str>,
) -> (StatusCode, Value) {
    let mut req = Request::post(path).header(header::CONTENT_TYPE, content_type);
    if let Some(key) = api_key {
        req = req.header(API_KEY_HEADER, key);
    }
    let req = req.body(Body::from(body.to_owned())).unwrap();
    let res = app(Data::embedded(), KEY.into())
        .oneshot(req)
        .await
        .unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn post_raw(body: &str, content_type: &str) -> (StatusCode, Value) {
    send(body, content_type, Some(KEY)).await
}

async fn post(body: Value) -> (StatusCode, Value) {
    post_raw(&body.to_string(), "application/json").await
}

fn names(body: &Value) -> Vec<&str> {
    body["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["name"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn single_person() {
    let (status, body) = post(json!({"people": [{"gender": "female", "year": 1987}]})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let n = &body["names"][0];
    assert_eq!(n["gender"], "female");
    assert_eq!(n["year"], 1987);
    assert_eq!(n["dataset_year"], 1984);
    assert!(n["name"].is_string());
}

#[tokio::test]
async fn mixed_people_in_order() {
    let (status, body) = post(json!({
        "people": [
            {"gender": "boy", "year": 1950},
            {"gender": "f", "year": 2024},
            {"gender": "male", "year": 2024},
        ]
    }))
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let got: Vec<(&str, u64)> = body["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                n["gender"].as_str().unwrap(),
                n["dataset_year"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(got, [("male", 1954), ("female", 2024), ("male", 2024)]);
}

#[tokio::test]
async fn forbidden_and_distinct() {
    for _ in 0..50 {
        let (status, body) = post(json!({
            "people": vec![json!({"gender": "male", "year": 1954}); 20],
            "forbidden": ["DAVID", "john"],
        }))
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let names = names(&body);
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), 20);
        assert!(!names.contains(&"David") && !names.contains(&"John"));
    }
}

#[tokio::test]
async fn runs_out_of_names() {
    let (status, body) = post(json!({
        "people": vec![json!({"gender": "female", "year": 2024}); 100],
        "forbidden": ["Olivia"],
    }))
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["error"].as_str().unwrap().contains("people[99]"),
        "{body}"
    );
}

#[tokio::test]
async fn invalid_bodies() {
    let too_many = json!({"people": vec![json!({"gender": "male", "year": 1990}); 101]});
    for (body, expected) in [
        (json!({}), StatusCode::UNPROCESSABLE_ENTITY),
        (json!({"people": []}), StatusCode::UNPROCESSABLE_ENTITY),
        (too_many, StatusCode::UNPROCESSABLE_ENTITY),
        (
            json!({"people": [{"year": 1990}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"people": [{"gender": "other", "year": 1990}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"people": [{"gender": "male", "year": "1990"}]}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"people": [{"gender": "male", "year": 1990}], "forbiden": []}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({"people": [{"gender": "male", "year": 1990}], "weighted": "yes"}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (status, resp) = post(body.clone()).await;
        assert_eq!(status, expected, "{body}: {resp}");
        assert!(resp["error"].is_string(), "{body}: {resp}");
    }

    let (status, resp) = post_raw("{not json", "application/json").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{resp}");
    let (status, resp) = post_raw("{}", "text/plain").await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{resp}");
}

#[tokio::test]
async fn requires_api_key() {
    let body = json!({"people": [{"gender": "male", "year": 1990}]}).to_string();
    for key in [
        None,
        Some(""),
        Some("wrong"),
        Some("test-keyx"),
        Some("TEST-KEY"),
    ] {
        let (status, resp) = send(&body, "application/json", key).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{key:?}: {resp}");
        assert!(resp["error"].is_string(), "{key:?}: {resp}");
    }
    // Auth is checked before the body is parsed.
    let (status, _) = send("{not json", "application/json", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, resp) = send(&body, "application/json", Some(KEY)).await;
    assert_eq!(status, StatusCode::OK, "{resp}");
}

#[tokio::test]
async fn weighted_flag() {
    for weighted in [json!(true), json!(false)] {
        let (status, body) = post(json!({
            "people": vec![json!({"gender": "female", "year": 1964}); 5],
            "weighted": weighted,
        }))
        .await;
        assert_eq!(status, StatusCode::OK, "{weighted}: {body}");
        assert_eq!(names(&body).len(), 5);
    }
}

async fn post_surnames(body: Value) -> (StatusCode, Value) {
    send_to(
        "/surnames",
        &body.to_string(),
        "application/json",
        Some(KEY),
    )
    .await
}

#[tokio::test]
async fn surnames_distinct_and_forbidden() {
    for weighted in [true, false] {
        let (status, body) = post_surnames(json!({
            "count": 100,
            "forbidden": ["SMITH", "jones"],
            "weighted": weighted,
        }))
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let got: Vec<&str> = body["surnames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap())
            .collect();
        assert_eq!(got.len(), 100);
        assert_eq!(got.iter().collect::<HashSet<_>>().len(), 100);
        assert!(!got.contains(&"Smith") && !got.contains(&"Jones"));
    }
}

#[tokio::test]
async fn surnames_invalid_bodies() {
    for body in [
        json!({}),
        json!({"count": 0}),
        json!({"count": 101}),
        json!({"count": -1}),
        json!({"count": 1, "gender": "male"}),
    ] {
        let (status, resp) = post_surnames(body.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {resp}");
        assert!(resp["error"].is_string(), "{body}: {resp}");
    }
}

#[tokio::test]
async fn surnames_require_api_key() {
    let (status, _) = send_to("/surnames", r#"{"count": 1}"#, "application/json", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
