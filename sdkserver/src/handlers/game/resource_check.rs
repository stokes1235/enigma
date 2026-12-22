use crate::AppState;
use axum::{
    Json,
    extract::{OriginalUri, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{sync::LazyLock, time::Duration};

type Manifest = Map<String, Value>;

static GLOBAL_PC: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!("resource_3_9.json"))
        .expect("invalid bundled resource manifest")
});

#[derive(Deserialize)]
pub struct ResourceQuery {
    os_type: Option<String>,
    env_type: Option<String>,
    channel_id: Option<String>,
    lang: Option<String>,
    version: Option<String>,
}

// Optional packs have their own version numbers, independent of the game patch.
fn captured_manifest(query: &ResourceQuery) -> Option<Manifest> {
    if query.os_type.as_deref() != Some("2")
        || query.env_type.as_deref() != Some("4")
        || query.channel_id.as_deref() != Some("200")
    {
        return None;
    }
    let names = query.lang.as_deref()?.split(',');
    let mut versions = query.version.as_deref()?.split(',');
    let mut manifest = Manifest::new();
    for name in names {
        let row = GLOBAL_PC.get(name)?.get(versions.next()?)?;
        if !row.is_null() {
            manifest.insert(name.to_owned(), row.clone());
        }
    }
    versions.next().is_none().then_some(manifest)
}

pub async fn get(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    Query(query): Query<ResourceQuery>,
) -> Result<Json<Manifest>, StatusCode> {
    if let Some(manifest) = captured_manifest(&query) {
        return Ok(Json(manifest));
    }
    let path = uri.path_and_query().ok_or(StatusCode::BAD_REQUEST)?;
    let response = state
        .sdk
        .http_client
        .get(format!("https://optionalres-hw.sl916.com{path}"))
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    let body = response
        .bytes()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    let manifest: Manifest = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_GATEWAY)?;
    if !manifest.values().all(|v| {
        v["res"].is_array() && v["latest_ver"].is_string() && v["download_url"].is_string()
    }) {
        return Err(StatusCode::BAD_GATEWAY);
    }
    Ok(Json(manifest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(names: &str, versions: &str) -> ResourceQuery {
        ResourceQuery {
            os_type: Some("2".into()),
            env_type: Some("4".into()),
            channel_id: Some("200".into()),
            lang: Some(names.into()),
            version: Some(versions.into()),
        }
    }

    #[test]
    fn current_and_missing_packs_keep_their_own_versions() {
        let manifest =
            captured_manifest(&query("res-HD,en-HD,res-opsodache", "109.130,109.0,109.0")).unwrap();
        assert_eq!(manifest["res-HD"]["res"], serde_json::json!([]));
        assert!(!manifest.contains_key("en-HD"));
        assert_eq!(manifest["res-opsodache"]["latest_ver"], "109.130");
        assert_eq!(
            manifest["res-opsodache"]["res"].as_array().unwrap().len(),
            1
        );
    }

    #[test]
    fn unknown_and_mismatched_requests_use_the_upstream() {
        for (names, versions) in [
            ("res-HD", "109.129"),
            ("res-HD", "110.0"),
            ("res-HD", "110.130"),
            ("res-HD,en-HD", "109.130"),
            ("res-HD", "109.130,109.0"),
        ] {
            assert!(captured_manifest(&query(names, versions)).is_none());
        }
        let mut other = query("res-HD", "109.130");
        other.channel_id = Some("201".into());
        assert!(captured_manifest(&other).is_none());
    }
}
