use super::helpers::{TestApp, expect_status, read_json, send, spawn_app, unique_email};
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

fn assert_public_json(value: &Value) {
    match value {
        Value::Object(fields) => {
            assert!(!fields.contains_key("uploaded_by_ip"));
            assert!(!fields.contains_key("report_reasons"));
            for child in fields.values() {
                assert_public_json(child);
            }
        }
        Value::Array(items) => {
            for item in items {
                assert_public_json(item);
            }
        }
        _ => {}
    }
}

fn request(method: &str, path: &str, token: Option<&str>, body: Value) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    builder.body(Body::from(body.to_string())).unwrap()
}
async fn account(app: &TestApp) -> (String, Uuid) {
    let response = send(
        &app.app,
        request(
            "POST",
            "/api/v1/auth/register",
            None,
            json!({"email":unique_email("security"),"password":"SecurePassword123!"}),
        ),
    )
    .await;
    let value: Value = read_json(expect_status(response, StatusCode::OK).await).await;
    (
        value["token"].as_str().unwrap().into(),
        Uuid::parse_str(value["user"]["id"].as_str().unwrap()).unwrap(),
    )
}
async fn lettering(app: &TestApp, owner: Uuid, status: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO letterings(id,city_id,contributor_tag,image_url,thumbnail_small,thumbnail_medium,thumbnail_large,location,pin_code,status,user_id,uploaded_by_ip,report_reasons,detected_text) VALUES($1,'0194f123-4567-7abc-8def-0123456789ab','Tester','https://example.test/image','small','medium','large',ST_GeogFromText('POINT(77 12)'),'560001',$2,$3,'203.0.113.1','[\"private report\"]','Security fixture')")
        .bind(id).bind(status).bind(owner).execute(&app.db).await.unwrap();
    id
}
#[sqlx::test]
async fn public_responses_exclude_private_fields_and_hidden_records(pool: sqlx::PgPool) {
    let app = spawn_app(&pool).await;
    let (token, owner) = account(&app).await;
    let visible = lettering(&app, owner, "APPROVED").await;
    let hidden = lettering(&app, owner, "REJECTED").await;
    let response = send(
        &app.app,
        request(
            "GET",
            &format!("/api/v1/letterings/{visible}"),
            None,
            Value::Null,
        ),
    )
    .await;
    let value: Value = read_json(expect_status(response, StatusCode::OK).await).await;
    assert!(value.get("uploaded_by_ip").is_none());
    assert!(value.get("report_reasons").is_none());
    for path in [
        "/api/v1/letterings",
        "/api/v1/letterings/search?q=Security",
        "/api/v1/contributors/Tester",
    ] {
        let response = send(&app.app, request("GET", path, None, Value::Null)).await;
        let body: Value = read_json(expect_status(response, StatusCode::OK).await).await;
        assert_public_json(&body);
        assert!(body.to_string().contains(&visible.to_string()));
    }

    for suffix in ["", "/download", "/revisits", "/similar"] {
        let response = send(
            &app.app,
            request(
                "GET",
                &format!("/api/v1/letterings/{hidden}{suffix}"),
                None,
                Value::Null,
            ),
        )
        .await;
        expect_status(response, StatusCode::NOT_FOUND).await;
    }
    let response = send(
        &app.app,
        request(
            "GET",
            &format!("/api/v1/letterings/{hidden}"),
            Some(&token),
            Value::Null,
        ),
    )
    .await;
    expect_status(response, StatusCode::OK).await;
    let encoded = hidden.to_string().replace('-', "%2D");
    expect_status(
        send(
            &app.app,
            request(
                "GET",
                &format!("/api/v1/letterings/{encoded}"),
                None,
                Value::Null,
            ),
        )
        .await,
        StatusCode::NOT_FOUND,
    )
    .await;
    let (other, _) = account(&app).await;
    let response = send(
        &app.app,
        request(
            "GET",
            &format!("/api/v1/letterings/{hidden}"),
            Some(&other),
            Value::Null,
        ),
    )
    .await;
    expect_status(response, StatusCode::NOT_FOUND).await;
}
#[sqlx::test]
async fn concurrent_reset_is_single_use_and_revokes_old_sessions(pool: sqlx::PgPool) {
    let app = spawn_app(&pool).await;
    let (token, user) = account(&app).await;
    let raw = Uuid::now_v7().to_string();
    sqlx::query("INSERT INTO password_reset_tokens(id,user_id,token_hash,expires_at) VALUES($1,$2,$3,NOW()+INTERVAL '1 hour')")
        .bind(Uuid::now_v7()).bind(user).bind(format!("{:x}", Sha256::digest(raw.as_bytes()))).execute(&app.db).await.unwrap();
    let body = json!({"token":raw,"new_password":"ReplacementPassword123!"});
    let (first, second) = tokio::join!(
        send(
            &app.app,
            request("POST", "/api/v1/auth/reset-password", None, body.clone())
        ),
        send(
            &app.app,
            request("POST", "/api/v1/auth/reset-password", None, body)
        )
    );
    let mut statuses = vec![first.status().as_u16(), second.status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 400]);
    let response = send(
        &app.app,
        request("GET", "/api/v1/auth/me", Some(&token), Value::Null),
    )
    .await;
    expect_status(response, StatusCode::UNAUTHORIZED).await;
}

#[sqlx::test]
async fn collection_picker_pages_only_the_current_owners_public_and_private_collections(
    pool: sqlx::PgPool,
) {
    let app = spawn_app(&pool).await;
    let (token, owner) = account(&app).await;
    let (other_token, other) = account(&app).await;
    let mut owned = Vec::new();
    let mut other_ids = Vec::new();
    for (user, ids) in [(owner, &mut owned), (other, &mut other_ids)] {
        for is_public in [true, false] {
            let id = Uuid::now_v7();
            sqlx::query("INSERT INTO collections(id,name,creator_tag,is_public,owner_user_id,created_at) VALUES($1,'My collection','Shared display name',$2,$3,'2026-11-01T00:00:00Z')")
                .bind(id).bind(is_public).bind(user).execute(&pool).await.unwrap();
            ids.push(id);
        }
    }
    let visible = lettering(&app, owner, "APPROVED").await;
    let hidden = lettering(&app, owner, "REJECTED").await;
    for lettering in [visible, hidden] {
        sqlx::query("INSERT INTO collection_items(collection_id,lettering_id) VALUES($1,$2)")
            .bind(owned[0])
            .bind(lettering)
            .execute(&pool)
            .await
            .unwrap();
    }
    expect_status(
        send(
            &app.app,
            request("GET", "/api/v1/me/collections", None, Value::Null),
        )
        .await,
        StatusCode::UNAUTHORIZED,
    )
    .await;
    let mut seen = Vec::new();
    for offset in 0..2 {
        let path = format!("/api/v1/me/collections?limit=1&offset={offset}");
        let body: Value = read_json(
            expect_status(
                send(&app.app, request("GET", &path, Some(&token), Value::Null)).await,
                StatusCode::OK,
            )
            .await,
        )
        .await;
        assert_eq!(body["total"], 2);
        assert_eq!(body["limit"], 1);
        assert_eq!(body["offset"], offset);
        let row = &body["items"][0];
        assert!(row.get("owner_user_id").is_none());
        seen.push(Uuid::parse_str(row["id"].as_str().unwrap()).unwrap());
        if row["id"] == owned[0].to_string() {
            assert_eq!(row["item_count"], 1);
        }
    }
    let mut ordered = owned.clone();
    ordered.sort_by(|a, b| b.cmp(a));
    assert_eq!(seen, ordered);
    let other_body: Value = read_json(
        expect_status(
            send(
                &app.app,
                request(
                    "GET",
                    "/api/v1/me/collections",
                    Some(&other_token),
                    Value::Null,
                ),
            )
            .await,
            StatusCode::OK,
        )
        .await,
    )
    .await;
    assert_eq!(other_body["total"], 2);
    for row in other_body["items"].as_array().unwrap() {
        assert!(other_ids.iter().any(|id| row["id"] == id.to_string()));
    }
    for auth in [None, Some(token.as_str())] {
        let public: Value = read_json(
            expect_status(
                send(
                    &app.app,
                    request("GET", "/api/v1/collections", auth, Value::Null),
                )
                .await,
                StatusCode::OK,
            )
            .await,
        )
        .await;
        let rows = public["items"].as_array().unwrap();
        for id in [owned[0], other_ids[0]] {
            assert!(rows.iter().any(|row| row["id"] == id.to_string()));
        }
        for id in [owned[1], other_ids[1]] {
            assert!(!rows.iter().any(|row| row["id"] == id.to_string()));
        }
    }
    expect_status(
        send(
            &app.app,
            request(
                "GET",
                "/api/v1/me/collections?limit=0",
                Some(&token),
                Value::Null,
            ),
        )
        .await,
        StatusCode::BAD_REQUEST,
    )
    .await;
    sqlx::query("UPDATE users SET session_version=session_version+1 WHERE id=$1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    expect_status(
        send(
            &app.app,
            request("GET", "/api/v1/me/collections", Some(&token), Value::Null),
        )
        .await,
        StatusCode::UNAUTHORIZED,
    )
    .await;
}
#[sqlx::test]
async fn private_collections_require_the_owner(pool: sqlx::PgPool) {
    let app = spawn_app(&pool).await;
    let (token, owner) = account(&app).await;
    let (other, _) = account(&app).await;
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO collections(id,name,creator_tag,is_public,owner_user_id) VALUES($1,'Private','Tester',false,$2)")
        .bind(id).bind(owner).execute(&app.db).await.unwrap();
    for (token, status) in [
        (None, StatusCode::NOT_FOUND),
        (Some(other.as_str()), StatusCode::NOT_FOUND),
        (Some(token.as_str()), StatusCode::OK),
    ] {
        let response = send(
            &app.app,
            request(
                "GET",
                &format!("/api/v1/collections/{id}"),
                token,
                Value::Null,
            ),
        )
        .await;
        expect_status(response, status).await;
    }
}
#[sqlx::test]
async fn deletion_anonymizes_contributions_and_revokes_session(pool: sqlx::PgPool) {
    let app = spawn_app(&pool).await;
    let (token, owner) = account(&app).await;
    let id = lettering(&app, owner, "APPROVED").await;
    let private_collection = Uuid::now_v7();
    let public_collection = Uuid::now_v7();
    for (collection, public) in [(private_collection, false), (public_collection, true)] {
        sqlx::query("INSERT INTO collections(id,name,creator_tag,is_public,owner_user_id) VALUES($1,'Fixture','Personal name',$2,$3)")
            .bind(collection).bind(public).bind(owner).execute(&app.db).await.unwrap();
    }
    sqlx::query("INSERT INTO comments(id,lettering_id,user_id,content,user_ip) VALUES($1,$2,$3,'Personal text','203.0.113.1')")
        .bind(Uuid::now_v7()).bind(id).bind(owner).execute(&app.db).await.unwrap();
    let response = send(
        &app.app,
        request(
            "DELETE",
            "/api/v1/me/account",
            Some(&token),
            json!({"password":"SecurePassword123!"}),
        ),
    )
    .await;
    expect_status(response, StatusCode::NO_CONTENT).await;
    let comments: (
        Option<Uuid>,
        String,
        Option<sqlx::types::ipnetwork::IpNetwork>,
    ) = sqlx::query_as("SELECT user_id,content,user_ip FROM comments WHERE lettering_id=$1")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(comments, (None, "[deleted]".into(), None));
    let retained: Vec<(Uuid, Option<Uuid>, String)> =
        sqlx::query_as("SELECT id,owner_user_id,creator_tag FROM collections WHERE id=ANY($1)")
            .bind(vec![private_collection, public_collection])
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(
        retained,
        vec![(public_collection, None, "Anonymous".into())]
    );
    let row: (
        Option<Uuid>,
        String,
        Option<sqlx::types::ipnetwork::IpNetwork>,
    ) = sqlx::query_as("SELECT user_id,contributor_tag,uploaded_by_ip FROM letterings WHERE id=$1")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(row, (None, "Anonymous".into(), None));
    expect_status(
        send(
            &app.app,
            request("GET", "/api/v1/auth/me", Some(&token), Value::Null),
        )
        .await,
        StatusCode::UNAUTHORIZED,
    )
    .await;
}

#[sqlx::test]
async fn missing_invalid_and_expired_sessions_return_unauthorized(pool: sqlx::PgPool) {
    let app = spawn_app(&pool).await;
    let (_, id) = account(&app).await;
    let claims = api::presentation::http::middleware::user::UserClaims {
        sub: id.to_string(),
        email: "fixture@example.com".into(),
        role: "USER".into(),
        exp: 1,
        session_version: 0,
    };
    let expired = jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &claims,
        &jsonwebtoken::EncodingKey::from_secret(b"test-jwt-secret"),
    )
    .unwrap();
    for token in [None, Some("invalid"), Some(expired.as_str())] {
        expect_status(
            send(
                &app.app,
                request("GET", "/api/v1/auth/me", token, Value::Null),
            )
            .await,
            StatusCode::UNAUTHORIZED,
        )
        .await;
    }
}

#[sqlx::test]
async fn deleting_an_account_during_an_upload_edit_completes_without_deadlock(pool: sqlx::PgPool) {
    use std::time::Duration;
    let app = spawn_app(&pool).await;
    let (token, user) = account(&app).await;
    let id = lettering(&app, user, "APPROVED").await;
    let gate = i64::from_be_bytes(Uuid::now_v7().as_bytes()[8..].try_into().unwrap());
    sqlx::raw_sql(&format!("CREATE FUNCTION pause_metadata_insert() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_advisory_xact_lock({gate}); RETURN NEW; END $$; CREATE TRIGGER pause_metadata_insert BEFORE INSERT ON lettering_metadata_history FOR EACH ROW EXECUTE FUNCTION pause_metadata_insert()"))
        .execute(&pool).await.unwrap();
    let mut blocker = pool.begin().await.unwrap();
    let blocker_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *blocker)
        .await
        .unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(gate)
        .execute(&mut *blocker)
        .await
        .unwrap();
    let edit_router = app.app.clone();
    let edit = request(
        "PATCH",
        &format!("/api/v1/me/letterings/{id}"),
        Some(&token),
        json!({"description":"Edited before account deletion"}),
    );
    let edit = tokio::spawn(async move { send(&edit_router, edit).await });
    let edit_pid = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let waiting: Option<i32> = sqlx::query_scalar("SELECT pid FROM pg_stat_activity WHERE datname=current_database() AND $1=ANY(pg_blocking_pids(pid))")
                .bind(blocker_pid).fetch_optional(&pool).await.unwrap();
            if let Some(pid) = waiting { break pid; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.expect("edit did not reach the history insert");
    let delete_router = app.app.clone();
    let deletion = request(
        "DELETE",
        "/api/v1/me/account",
        Some(&token),
        json!({"password":"SecurePassword123!"}),
    );
    let deletion = tokio::spawn(async move { send(&delete_router, deletion).await });
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname=current_database() AND $1=ANY(pg_blocking_pids(pid)))")
                .bind(edit_pid).fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }).await.expect("deletion did not wait for the in-flight edit");
    blocker.rollback().await.unwrap();
    let (edit, deletion) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(edit, deletion)
    })
    .await
    .unwrap();
    expect_status(edit.unwrap(), StatusCode::OK).await;
    expect_status(deletion.unwrap(), StatusCode::NO_CONTENT).await;
    let record: (Option<Uuid>, String, Option<String>) =
        sqlx::query_as("SELECT user_id,contributor_tag,description FROM letterings WHERE id=$1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        record,
        (
            None,
            "Anonymous".into(),
            Some("Edited before account deletion".into())
        )
    );
    expect_status(
        send(
            &app.app,
            request(
                "PATCH",
                &format!("/api/v1/me/letterings/{id}"),
                Some(&token),
                json!({"description":"Too late"}),
            ),
        )
        .await,
        StatusCode::UNAUTHORIZED,
    )
    .await;
}

#[sqlx::test]
async fn concurrent_recovery_requests_leave_only_one_active_token(pool: sqlx::PgPool) {
    let app = spawn_app(&pool).await;
    let (_, id) = account(&app).await;
    let email: String = sqlx::query_scalar("SELECT email FROM users WHERE id=$1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let forgot = || {
        request(
            "POST",
            "/api/v1/auth/forgot-password",
            None,
            json!({"email":email}),
        )
    };
    let (a, b) = tokio::join!(send(&app.app, forgot()), send(&app.app, forgot()));
    let first: Value = read_json(expect_status(a, StatusCode::OK).await).await;
    let second: Value = read_json(expect_status(b, StatusCode::OK).await).await;
    assert_eq!(first, second);
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE used_at IS NULL)
        FROM password_reset_tokens WHERE user_id=$1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (2, 1));
}
