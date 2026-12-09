//! Log level ranking tests, kept out of the oversize debug
//! module so its line count does not grow.

use crate::debug::level_rank;

#[test]
fn level_rank_orders_severity_and_defaults_unknown_to_info() {
    assert!(level_rank("error") < level_rank("warn"));
    assert!(level_rank("warn") < level_rank("info"));
    assert!(level_rank("info") < level_rank("debug"));
    assert!(level_rank("debug") < level_rank("trace"));
    assert_eq!(level_rank("ERROR"), level_rank("error"));
    assert_eq!(level_rank("Warn"), level_rank("warn"));
    assert_eq!(level_rank("notice"), level_rank("info"));
    assert_eq!(level_rank(""), level_rank("info"));
}
