use once_cell::sync::Lazy;

pub static LISTEN_ADDR: Lazy<String> =
    Lazy::new(|| std::env::var("LISTEN_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string()));

pub static UPSTREAM_URL: Lazy<String> = Lazy::new(|| {
    std::env::var("UPSTREAM_URL").unwrap_or_else(|_| "http://localhost:11434".to_string())
});
