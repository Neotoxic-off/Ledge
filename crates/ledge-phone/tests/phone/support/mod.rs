//! The fake phone and the service under test.

pub mod desk;
pub mod phone;
pub mod tls;

pub type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
