use std::env;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use rovo::aide::axum::IntoApiResponse;
use rovo::aide::openapi::OpenApi;
use rovo::routing::post;
use rovo::{Router, rovo};
use schemars::JsonSchema;
use serde::Serialize;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use torialink_common::shutdown_signal;
use tracing::info;

#[derive(Clone)]
struct AppState {
    pool: PgPool,
}

#[derive(Serialize, JsonSchema)]
struct ApiResponse {
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

impl ApiResponse {
    fn ok() -> Self {
        Self {
            status: "ok".into(),
            message: None,
        }
    }

    fn error(message: impl Into<String>) -> Self {
        Self {
            status: "error".into(),
            message: Some(message.into()),
        }
    }
}

/// Consume a user verification session
///
/// # Path Parameters
///
/// user_id: The user ID
///
/// # Responses
///
/// 200: Json<ApiResponse> - Verification session consumed successfully
/// 404: Json<ApiResponse> - Verification session not found
/// 500: Json<ApiResponse> - Internal server error
///
/// # Metadata
///
/// @tag verification
#[rovo]
async fn verify(State(state): State<AppState>, Path(user_id): Path<i64>) -> impl IntoApiResponse {
    let result = sqlx::query!(
        "UPDATE verification_sessions SET consumed = TRUE WHERE user_id = $1",
        user_id
    )
    .execute(&state.pool)
    .await;

    match result {
        Ok(res) => {
            if res.rows_affected() == 0 {
                (
                    StatusCode::NOT_FOUND,
                    Json(ApiResponse::error("session not found")),
                )
            } else {
                (StatusCode::OK, Json(ApiResponse::ok()))
            }
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiResponse::error(e.to_string())),
        ),
    }
}

#[tokio::main]
async fn main() {
    _ = dotenvy::dotenv();

    tracing_subscriber::fmt().init();

    let database_url = env::var("DATABASE_URL").expect("DATABASE_URL is not set");
    let pool = PgPoolOptions::new()
        .connect(&database_url)
        .await
        .expect("failed to connect to database");

    let mut api = OpenApi::default();
    api.info.title = "Torialink API".to_owned();

    let router = Router::new()
        .route("/verify/{user_id}", post(verify))
        .with_oas(api)
        .with_swagger("/")
        .with_state(AppState { pool });
    let listener = TcpListener::bind("0.0.0.0:3000").await.unwrap();

    info!("Listening on http://127.0.0.1:3000");

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .unwrap();
}
