//! Milestone 4: the hour of the week, and training in parts: the merged
//! model equals the one-part model for every split, a retried part is not
//! counted twice, and the lineage names the snapshot.
//!
//! Run with `cargo test --test m4_training`.

mod common;

use common::{checkins, start};
use platform::contract::table::batch;
use platform::{
    Average, DirTable, Error, Faults, Faulty, Held, Kind, Merge, Model, Partial, Table, TempDir,
    TimeRange, TrainPlan, When, hour_of_week, hours_of_week, split, train, utc,
};

// The contract, one test for each clause, on the course's average.
platform::trainer_contract!(Held::new(Average));

/// (seconds since 1970 UTC, hour of the week in Amsterdam), from Python's
/// `zoneinfo` for Europe/Amsterdam: the instants around every change of
/// the clock from 2020 to 2030, and forty more from 2000 to 2040, drawn at
/// random with seed 5.
const ZONEINFO: [(i64, u8); 172] = [
    (1585439999, 144),
    (1585443599, 145),
    (1585443600, 147),
    (1585443601, 147),
    (1585447199, 147),
    (1585447200, 148),
    (1603583999, 145),
    (1603587599, 146),
    (1603587600, 146),
    (1603587601, 146),
    (1603591199, 146),
    (1603591200, 147),
    (1616889599, 144),
    (1616893199, 145),
    (1616893200, 147),
    (1616893201, 147),
    (1616896799, 147),
    (1616896800, 148),
    (1635638399, 145),
    (1635641999, 146),
    (1635642000, 146),
    (1635642001, 146),
    (1635645599, 146),
    (1635645600, 147),
    (1648339199, 144),
    (1648342799, 145),
    (1648342800, 147),
    (1648342801, 147),
    (1648346399, 147),
    (1648346400, 148),
    (1667087999, 145),
    (1667091599, 146),
    (1667091600, 146),
    (1667091601, 146),
    (1667095199, 146),
    (1667095200, 147),
    (1679788799, 144),
    (1679792399, 145),
    (1679792400, 147),
    (1679792401, 147),
    (1679795999, 147),
    (1679796000, 148),
    (1698537599, 145),
    (1698541199, 146),
    (1698541200, 146),
    (1698541201, 146),
    (1698544799, 146),
    (1698544800, 147),
    (1711843199, 144),
    (1711846799, 145),
    (1711846800, 147),
    (1711846801, 147),
    (1711850399, 147),
    (1711850400, 148),
    (1729987199, 145),
    (1729990799, 146),
    (1729990800, 146),
    (1729990801, 146),
    (1729994399, 146),
    (1729994400, 147),
    (1743292799, 144),
    (1743296399, 145),
    (1743296400, 147),
    (1743296401, 147),
    (1743299999, 147),
    (1743300000, 148),
    (1761436799, 145),
    (1761440399, 146),
    (1761440400, 146),
    (1761440401, 146),
    (1761443999, 146),
    (1761444000, 147),
    (1774742399, 144),
    (1774745999, 145),
    (1774746000, 147),
    (1774746001, 147),
    (1774749599, 147),
    (1774749600, 148),
    (1792886399, 145),
    (1792889999, 146),
    (1792890000, 146),
    (1792890001, 146),
    (1792893599, 146),
    (1792893600, 147),
    (1806191999, 144),
    (1806195599, 145),
    (1806195600, 147),
    (1806195601, 147),
    (1806199199, 147),
    (1806199200, 148),
    (1824940799, 145),
    (1824944399, 146),
    (1824944400, 146),
    (1824944401, 146),
    (1824947999, 146),
    (1824948000, 147),
    (1837641599, 144),
    (1837645199, 145),
    (1837645200, 147),
    (1837645201, 147),
    (1837648799, 147),
    (1837648800, 148),
    (1856390399, 145),
    (1856393999, 146),
    (1856394000, 146),
    (1856394001, 146),
    (1856397599, 146),
    (1856397600, 147),
    (1869091199, 144),
    (1869094799, 145),
    (1869094800, 147),
    (1869094801, 147),
    (1869098399, 147),
    (1869098400, 148),
    (1887839999, 145),
    (1887843599, 146),
    (1887843600, 146),
    (1887843601, 146),
    (1887847199, 146),
    (1887847200, 147),
    (1901145599, 144),
    (1901149199, 145),
    (1901149200, 147),
    (1901149201, 147),
    (1901152799, 147),
    (1901152800, 148),
    (1919289599, 145),
    (1919293199, 146),
    (1919293200, 146),
    (1919293201, 146),
    (1919296799, 146),
    (1919296800, 147),
    (1495248796, 124),
    (1716633950, 132),
    (2084936722, 126),
    (1008973047, 119),
    (1946601837, 4),
    (1481521307, 6),
    (1058038812, 141),
    (1283520454, 111),
    (1189792763, 115),
    (1745104959, 145),
    (1954002897, 43),
    (1476195924, 40),
    (1764356199, 115),
    (2114402356, 78),
    (1165673155, 135),
    (2179214114, 106),
    (1482118444, 4),
    (974847308, 47),
    (1412108497, 46),
    (1823182518, 161),
    (1546868622, 14),
    (1337689304, 38),
    (1782995064, 86),
    (1289432239, 72),
    (1101157028, 21),
    (1244685557, 75),
    (1901962175, 36),
    (1218769331, 101),
    (1230669884, 45),
    (950496280, 3),
    (958094681, 99),
    (1396488957, 75),
    (1409427084, 141),
    (1302858796, 107),
    (1304207494, 145),
    (1567962926, 163),
    (1620245981, 70),
    (1373796372, 156),
    (2104658379, 61),
    (1386445461, 140),
];

#[test]
fn the_hour_of_the_week_is_amsterdams() {
    assert_eq!(utc(2026, 12, 14, 7, 0), 1_797_231_600);
    assert_eq!(hour_of_week(utc(2026, 12, 14, 7, 0)), 8, "Monday 08:00");
    assert_eq!(
        hour_of_week(utc(2026, 1, 4, 23, 0)),
        0,
        "Monday 00:00 in winter"
    );
    assert_eq!(
        hour_of_week(utc(2026, 7, 5, 22, 0)),
        0,
        "Monday 00:00 in summer"
    );
    assert_eq!(hour_of_week(utc(2026, 7, 5, 21, 59)), 167, "Sunday 23:59");
}

#[test]
fn the_clock_changes_are_where_the_directive_puts_them() {
    // 29 March 2026: 02:00 does not happen.
    assert_eq!(hour_of_week(utc(2026, 3, 29, 0, 30)), 145);
    assert_eq!(hour_of_week(utc(2026, 3, 29, 1, 30)), 147);
    // 25 October 2026: 02:00 happens twice.
    assert_eq!(hour_of_week(utc(2026, 10, 25, 0, 30)), 146);
    assert_eq!(hour_of_week(utc(2026, 10, 25, 1, 30)), 146);
    assert_eq!(hour_of_week(utc(2026, 10, 25, 2, 30)), 147);
    for (t, want) in ZONEINFO {
        assert_eq!(hour_of_week(t), want, "the hour of the week at {t}");
    }
}

#[test]
fn the_hour_steps_by_one_except_at_the_changes() {
    let from = utc(2026, 1, 1, 0, 0);
    let to = utc(2027, 1, 1, 0, 0);
    let mut jumps = Vec::new();
    let mut t = from;
    while t < to {
        let (a, b) = (hour_of_week(t), hour_of_week(t + 3600));
        assert!(a < 168);
        if (u32::from(a) + 1) % 168 != u32::from(b) {
            jumps.push((t, a, b));
        }
        t += 3600;
    }
    assert_eq!(
        jumps,
        [
            (utc(2026, 3, 29, 0, 0), 145, 147),
            (utc(2026, 10, 25, 0, 0), 146, 146)
        ],
        "one hour skipped in March and one repeated in October"
    );
}

#[test]
fn the_hours_of_a_range_count_the_changes() {
    let week = |y: i64, m: u32, d: u32| {
        let from = utc(y, m, d, 0, 0);
        hours_of_week(TimeRange::new(from, from + 7 * 86_400)).unwrap()
    };
    let plain = week(2026, 11, 2);
    assert_eq!(plain.len(), 168);
    assert!(
        plain.iter().all(|h| *h == 1),
        "an ordinary week counts each hour once"
    );
    let october = week(2026, 10, 19);
    assert_eq!((october[146], october.iter().sum::<u64>()), (2, 168));
    // The UTC week holds 168 hours; Amsterdam's 25 October holds 25.
    let march = week(2026, 3, 23);
    assert_eq!((march[146], march.iter().sum::<u64>()), (0, 168));
    let from = utc(2026, 11, 2, 0, 0);
    assert!(matches!(
        hours_of_week(TimeRange::new(from + 1, from + 7200)),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        hours_of_week(TimeRange::new(from, from - 3600)),
        Err(Error::Invalid(_))
    ));
    assert_eq!(
        hours_of_week(TimeRange::new(from, from))
            .unwrap()
            .iter()
            .sum::<u64>(),
        0
    );
}

#[test]
fn a_split_is_even_in_order_and_never_empty() {
    let files: Vec<String> = (0..7).map(|i| format!("f{i}")).collect();
    let sizes = |w: usize| -> Vec<usize> { split(&files, w).iter().map(Vec::len).collect() };
    assert_eq!(sizes(3), [3, 2, 2]);
    assert_eq!(sizes(1), [7]);
    assert_eq!(sizes(0), [7], "0 workers are taken as 1");
    assert_eq!(sizes(7), [1; 7]);
    assert_eq!(sizes(20), [1; 7], "no empty parts");
    for w in 1..=10 {
        assert_eq!(
            split(&files, w).concat(),
            files,
            "{w} workers: every file, in order"
        );
    }
    assert!(split(&[], 4).is_empty());
}

#[test]
fn a_part_sent_twice_counts_once_and_overlaps_are_refused() {
    let part = |files: &[&str], n: u64| Partial {
        files: files.iter().map(|f| (*f).to_owned()).collect(),
        checkins: [((112, 8), n)].into_iter().collect(),
    };
    let range = TimeRange::new(utc(2026, 11, 2, 0, 0), utc(2026, 11, 9, 0, 0));
    let mut merge = Merge::new();
    merge.take(part(&["a", "b"], 3)).unwrap();
    merge.take(part(&["c"], 4)).unwrap();
    merge.take(part(&["a", "b"], 3)).unwrap();
    assert_eq!(
        merge.model(range).unwrap().checkins[&(112, 8)],
        7,
        "a, b once, and c"
    );
    assert!(matches!(
        merge.take(part(&["b", "d"], 1)),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(merge.take(part(&[], 1)), Err(Error::Conflict(_))));
    assert_eq!(
        merge.model(range).unwrap().checkins[&(112, 8)],
        7,
        "unchanged"
    );
    assert_eq!(merge.covered().len(), 3);
    assert_eq!(merge.model(range).unwrap().forecast(112, 8), 7.0);
}

/// A table of four weeks of check-ins, a commit every six hours.
fn four_weeks() -> (TempDir, DirTable, Vec<platform::CheckIn>) {
    let dir = TempDir::new("train");
    let mut table = DirTable::create(dir.path()).unwrap();
    let events = checkins(4, start(), 4 * 168, 0);
    for (i, chunk) in events.chunks(events.len().div_ceil(112)).enumerate() {
        table
            .commit(&batch("w", i as u64 + 1, i as i64, chunk.to_vec()))
            .unwrap();
    }
    (dir, table, events)
}

fn plan(version: u64, range: TimeRange, workers: usize) -> TrainPlan {
    TrainPlan {
        table: "trips_events".to_owned(),
        version,
        range,
        workers,
        attempts: 2,
        code: "3f9c2e1".to_owned(),
        config: "train.toml".to_owned(),
        seed: 20_261_209,
    }
}

fn weeks(first: i64, n: i64) -> TimeRange {
    TimeRange::new(
        start() + first * 7 * 86_400,
        start() + (first + n) * 7 * 86_400,
    )
}

#[test]
fn the_model_is_the_average_by_station_and_hour_of_the_week() {
    let (_dir, table, events) = four_weeks();
    let range = weeks(1, 2);
    let (model, _) = train(
        &table,
        &mut Average,
        &plan(table.latest().unwrap(), range, 1),
    )
    .unwrap();
    // Counted here a second way, straight from the events.
    let mut want = Model::default();
    for e in events
        .iter()
        .filter(|e| e.kind == Kind::In && range.contains(e.event_time))
    {
        *want
            .checkins
            .entry((e.station_id, hour_of_week(e.event_time)))
            .or_insert(0) += 1;
    }
    want.hours = vec![2; 168];
    assert_eq!(model, want);
    let (s, h) = (112, hour_of_week(start() + 8 * 3600));
    assert_eq!(
        model.forecast(s, h),
        want.checkins.get(&(s, h)).copied().unwrap_or(0) as f64 / 2.0
    );
    assert_eq!(model.forecast(0, 0), 0.0, "a quiet station forecasts 0");
}

#[test]
fn every_split_gives_the_same_model_to_the_last_bit() {
    let (_dir, table, _) = four_weeks();
    let version = table.latest().unwrap();
    let files = table.snapshot(version).unwrap().files.len();
    let (one, _) = train(&table, &mut Average, &plan(version, weeks(0, 3), 1)).unwrap();
    for workers in (2..=files).step_by(5).chain([files, files + 3]) {
        let (many, lineage) =
            train(&table, &mut Average, &plan(version, weeks(0, 3), workers)).unwrap();
        assert_eq!(many, one, "{workers} workers");
        assert_eq!(lineage.files, files as u64);
    }
}

#[test]
fn a_retried_part_is_not_counted_twice() {
    let (_dir, table, _) = four_weeks();
    let version = table.latest().unwrap();
    let (want, want_lineage) = train(&table, &mut Average, &plan(version, weeks(0, 3), 4)).unwrap();
    // Each of the four parts in turn does its work, and its answer is lost.
    for call in 1..=4 {
        let faults = Faults::new();
        faults.fail(call, When::After);
        let mut trainer = Faulty::new(Average, faults.clone(), "trainer");
        let (got, lineage) = train(&table, &mut trainer, &plan(version, weeks(0, 3), 4)).unwrap();
        assert_eq!(faults.fired().len(), 1, "the fault struck");
        assert_eq!(faults.calls(), 5, "four parts and one retry");
        assert_eq!(got, want, "part {call} retried counts once");
        assert_eq!(lineage, want_lineage);
    }
    // A scan that fails is retried as well.
    let faults = Faults::new();
    faults.fail(3, When::Before);
    let scanning = Faulty::new(DirTable::open(_dir.path()).unwrap(), faults, "table");
    let (got, _) = train(&scanning, &mut Average, &plan(version, weeks(0, 3), 4)).unwrap();
    assert_eq!(got, want);
}

#[test]
fn a_part_that_fails_every_attempt_fails_the_run() {
    let (_dir, table, _) = four_weeks();
    let faults = Faults::new();
    faults.fail(2, When::Before);
    faults.fail(3, When::After);
    let mut trainer = Faulty::new(Average, faults, "trainer");
    assert_eq!(
        train(
            &table,
            &mut trainer,
            &plan(table.latest().unwrap(), weeks(0, 3), 4)
        ),
        Err(Error::Injected {
            call: 3,
            after: true
        }),
        "the second part fails both its attempts: no model"
    );
}

#[test]
fn the_lineage_names_the_snapshot_and_repeats_it() {
    let (dir, mut table, events) = four_weeks();
    let version = 60;
    let range = weeks(0, 2);
    let (model, lineage) = train(&table, &mut Average, &plan(version, range, 3)).unwrap();
    let snapshot = table.snapshot(version).unwrap();
    assert_eq!(lineage.table, "trips_events");
    assert_eq!((lineage.version, lineage.snapshot_ms), (60, snapshot.at_ms));
    assert_eq!((lineage.from, lineage.to), (range.from, range.to));
    assert_eq!(lineage.files, snapshot.files.len() as u64);
    let mut in_range = 0;
    for file in &snapshot.files {
        in_range += table.scan(&snapshot, file, range).unwrap().len() as u64;
    }
    assert_eq!(
        lineage.rows, in_range,
        "the rows of the range read, of both kinds"
    );
    assert_eq!(
        (lineage.code.as_str(), lineage.config.as_str(), lineage.seed),
        ("3f9c2e1", "train.toml", 20_261_209)
    );
    assert_eq!(
        (lineage.mae, lineage.in_service_mae, lineage.baseline_mae),
        (None, None, None),
        "the errors are the gate's to fill in"
    );
    // More commits, and the same version gives the same model.
    for i in 0..10 {
        table
            .commit(&batch(
                "late",
                i + 1,
                1000 + i as i64,
                events[..50].to_vec(),
            ))
            .unwrap();
    }
    let again = DirTable::open(dir.path()).unwrap();
    let (same, same_lineage) = train(&again, &mut Average, &plan(version, range, 7)).unwrap();
    assert_eq!(
        (same, same_lineage),
        (model, lineage),
        "a run repeated from its lineage"
    );
    assert!(matches!(
        train(&table, &mut Average, &plan(10_000, range, 1)),
        Err(Error::NoVersion(10_000))
    ));
}
