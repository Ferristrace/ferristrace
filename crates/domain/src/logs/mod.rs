mod errors;
mod log_search;
#[cfg(test)]
mod log_search_tests;
mod patterns;
#[cfg(test)]
mod patterns_tests;
mod ports;
mod value_objects;
#[cfg(test)]
mod value_objects_tests;

pub use errors::BadLogQuery;
pub use log_search::LogSearch;
pub use patterns::{
    DEFAULT_PATTERNS, LONGEST_BASELINE_NANOS, LogPattern, MAX_PATTERNS, PatternLimit, baseline_of,
};
pub use ports::LogReader;
pub use value_objects::{
    Buckets, DEFAULT_BUCKETS, DEFAULT_LOG_LIMIT, LogBucket, LogCursor, LogPage, LogQuery,
    MAX_BUCKETS, MAX_LOG_LIMIT,
};
