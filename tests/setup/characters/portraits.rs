use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use http_body_util::BodyExt;
use tower::ServiceExt;

use crate::{CARD, Fixture, fetch, picture, send, size};

/// A PNG of `width` by `height` in many colours, which compresses as badly as
/// a drawn card picture does.
fn drawn(width: u32, height: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(width, height, |x, y| {
        let seed = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503);
        image::Rgb([(seed >> 3) as u8, (seed >> 11) as u8, (x + y) as u8])
    })
    .write_to(&mut out, image::ImageFormat::Png)
    .expect("a PNG");
    out.into_inner()
}

async fn fetch_holding(fixture: &Fixture, path: &str, tag: &str) -> (StatusCode, HeaderMap, usize) {
    let request = Request::builder()
        .uri(path)
        .header(header::IF_NONE_MATCH, tag)
        .body(Body::empty())
        .expect("a request");
    let answer = fixture.app().oneshot(request).await.expect("an answer");
    let (status, headers) = (answer.status(), answer.headers().clone());
    let body = answer
        .into_body()
        .collect()
        .await
        .expect("a body")
        .to_bytes();
    (status, headers, body.len())
}

#[tokio::test]
async fn a_portrait_is_a_card_sized_jpeg_smaller_than_the_png() {
    let fixture = Fixture::new("characters-portrait");
    let replace = format!("/api/characters/{CARD}/picture");
    send(
        fixture.app(),
        "PUT",
        &replace,
        "image/png",
        drawn(1024, 1536),
    )
    .await;
    let (_, _, png) = fetch(fixture.app(), &replace).await;

    let (status, headers, portrait) =
        fetch(fixture.app(), &format!("/api/characters/{CARD}/portrait")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(size(&portrait), (512, 768));
    assert!(
        portrait.len() < png.len() / 2,
        "{} of {}",
        portrait.len(),
        png.len()
    );
    let (missing, _, _) = fetch(fixture.app(), "/api/characters/Nobody/portrait").await;
    assert_eq!(missing, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_picture_the_browser_holds_answers_not_modified_until_it_changes() {
    let fixture = Fixture::new("characters-picture-etag");
    let replace = format!("/api/characters/{CARD}/picture");
    for path in
        ["picture", "thumbnail", "portrait"].map(|size| format!("/api/characters/{CARD}/{size}"))
    {
        let (_, first, _) = fetch(fixture.app(), &path).await;
        let tag = first[header::ETAG].to_str().expect("a tag").to_owned();
        assert_eq!(first[header::CACHE_CONTROL], "private, no-cache", "{path}");

        let (held, headers, body) = fetch_holding(&fixture, &path, &tag).await;
        assert_eq!(held, StatusCode::NOT_MODIFIED, "{path}");
        assert_eq!(headers[header::ETAG].to_str().unwrap(), tag, "{path}");
        assert_eq!(body, 0, "{path}");

        send(
            fixture.app(),
            "PUT",
            &replace,
            "image/png",
            picture(64, 96, [path.len() as u8, 0, 0]),
        )
        .await;
        let (changed, headers, body) = fetch_holding(&fixture, &path, &tag).await;
        assert_eq!(changed, StatusCode::OK, "{path}");
        assert_ne!(headers[header::ETAG].to_str().unwrap(), tag, "{path}");
        assert!(body > 0, "{path}");
    }
}

#[tokio::test]
async fn a_url_that_names_its_version_is_kept_for_a_year() {
    let fixture = Fixture::new("characters-picture-pinned");

    let (status, headers, _) = fetch(
        fixture.app(),
        &format!("/api/characters/{CARD}/portrait?v=1765000000000"),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers[header::CACHE_CONTROL],
        "private, max-age=31536000, immutable"
    );
}

#[tokio::test]
async fn a_tall_portrait_crops_from_the_top_edge() {
    let fixture = Fixture::new("characters-portrait-top");
    let mut tall = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(256, 768, |_x, y| {
        if y < 384 {
            image::Rgb([240, 20, 20])
        } else {
            image::Rgb([20, 20, 240])
        }
    })
    .write_to(&mut tall, image::ImageFormat::Png)
    .expect("a PNG");
    send(
        fixture.app(),
        "PUT",
        &format!("/api/characters/{CARD}/picture"),
        "image/png",
        tall.into_inner(),
    )
    .await;

    for (kind, dims) in [("portrait", (512, 768)), ("thumbnail", (96, 144))] {
        let (status, _, bytes) =
            fetch(fixture.app(), &format!("/api/characters/{CARD}/{kind}")).await;
        assert_eq!(status, StatusCode::OK);
        let decoded = image::load_from_memory(&bytes).expect("a JPEG").to_rgb8();
        assert_eq!(decoded.dimensions(), dims);
        let pixel = decoded.get_pixel(dims.0 / 2, dims.1 - 4);
        assert!(
            pixel[0] > 200 && pixel[2] < 60,
            "{kind} bottom pixel was {pixel:?}"
        );
    }
}
