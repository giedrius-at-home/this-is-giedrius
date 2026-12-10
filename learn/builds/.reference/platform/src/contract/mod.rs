//! The contract tests, written against the traits. Given: they are the
//! specification of the seams, and you do not change them.
//!
//! Each module holds one function for each clause of a trait's contract,
//! generic over the implementation, and a macro that makes a `#[test]` of
//! each. The milestones' test files run them on this crate's simple parts:
//!
//! ```ignore
//! platform::log_contract!(platform::temp::Held::new(platform::MemLog::new(4)));
//! ```
//!
//! and later, in your own crate, the same macro runs them on an adapter
//! around one of your earlier builds, which is how the rubric's line "an
//! adapter that passes the contract tests" is checked:
//!
//! ```ignore
//! platform::table_contract!(platform::temp::Held::in_dir("table", MyTableAdapter::create));
//! ```
//!
//! The expression is evaluated afresh for every test, so every test starts
//! from an empty part.

pub mod log;
pub mod metrics;
pub mod registry;
pub mod server;
pub mod table;
pub mod trainer;

/// One `#[test]` for each named clause of a contract module.
#[doc(hidden)]
#[macro_export]
macro_rules! __contract_tests {
    ($module:ident, $make:expr, [$($name:ident),* $(,)?]) => {
        $(
            #[test]
            fn $name() {
                let mut held = $make;
                $crate::contract::$module::$name(&mut *held);
            }
        )*
    };
}

/// The event log's contract tests, on a [`crate::temp::Held`] log of at
/// least two partitions, empty.
#[macro_export]
macro_rules! log_contract {
    ($make:expr) => {
        $crate::__contract_tests!(
            log,
            $make,
            [
                offsets_count_up_from_zero_in_each_partition,
                records_read_back_byte_for_byte,
                a_read_stops_at_max_and_at_the_end,
                reading_past_the_end_is_an_error,
                an_unknown_partition_is_an_error,
                partitions_keep_their_own_order,
            ]
        );
    };
}

/// The table's contract tests, on a [`crate::temp::Held`] table, empty.
#[macro_export]
macro_rules! table_contract {
    ($make:expr) => {
        $crate::__contract_tests!(
            table,
            $make,
            [
                an_empty_table_is_version_0,
                a_commit_adds_one_version_and_one_file,
                a_repeated_commit_adds_nothing,
                writers_are_independent,
                a_commit_of_no_rows_records_progress,
                a_snapshot_does_not_move,
                a_scan_keeps_a_half_open_range,
                versions_and_files_that_do_not_exist_are_errors,
                a_bad_writer_id_is_refused,
                versions_are_found_by_time,
            ]
        );
    };
}

/// The trainer's contract tests, on a [`crate::temp::Held`] trainer that
/// counts check-ins of kind `in` as [`crate::Average`] does.
#[macro_export]
macro_rules! trainer_contract {
    ($make:expr) => {
        $crate::__contract_tests!(
            trainer,
            $make,
            [
                a_part_names_its_files,
                a_part_counts_check_ins_by_station_and_hour,
                parts_add_up_to_the_whole,
                a_part_fitted_again_is_the_same,
            ]
        );
    };
}

/// The registry's contract tests, on a [`crate::temp::Held`] registry,
/// empty.
#[macro_export]
macro_rules! registry_contract {
    ($make:expr) => {
        $crate::__contract_tests!(
            registry,
            $make,
            [
                an_empty_registry_has_no_newest,
                versions_count_up_and_the_newest_is_the_last,
                a_version_reads_back_as_published,
                a_rollback_points_to_an_old_version,
                a_rollback_to_nothing_changes_nothing,
            ]
        );
    };
}

/// The server core's contract tests. `$make` is a function from a
/// [`crate::ServerConfig`] to a new server core with no model.
#[macro_export]
macro_rules! server_contract {
    ($make:expr) => {
        $crate::__server_tests!(
            $make,
            [
                without_a_model_every_request_is_refused,
                an_answer_names_its_model_and_snapshot,
                the_queue_is_bounded,
                a_request_past_its_deadline_is_dropped,
                outcomes_come_in_order_of_arrival,
                a_station_that_does_not_exist_is_invalid,
                a_new_pointer_is_taken_up,
                the_old_model_is_served_when_the_registry_fails,
                an_old_model_says_it_is_stale,
            ]
        );
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __server_tests {
    ($make:expr, [$($name:ident),* $(,)?]) => {
        $(
            #[test]
            fn $name() {
                $crate::contract::server::$name(&$make);
            }
        )*
    };
}

/// The metrics' contract tests, on a [`crate::temp::Held`] set of metrics
/// with nothing declared.
#[macro_export]
macro_rules! metrics_contract {
    ($make:expr) => {
        $crate::__contract_tests!(
            metrics,
            $make,
            [
                the_exposition_is_the_text_format,
                a_histogram_is_cumulative_and_ends_at_inf,
                labels_are_sorted_and_escaped,
                a_family_is_declared_once_with_a_good_name,
                a_sample_needs_its_family_and_kind,
                bad_labels_are_refused,
                an_empty_label_is_no_label,
            ]
        );
    };
}
