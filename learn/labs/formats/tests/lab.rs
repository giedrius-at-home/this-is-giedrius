//! Checks that the lab's programs make what the lab's steps say.

use formats_lab::dump::dump;
use formats_lab::encode::{delta, dictionary, hex, hybrid_bytes};
use formats_lab::layouts::{columns, csv, rows};
use formats_lab::names::Kind;
use formats_lab::parquet::lesson_file;
use formats_lab::read::{Chunk, chunks, footer, footer_length};
use formats_lab::table::{SIX, STATIONS, stamp, trips};
use formats_lab::thrift::Reader;

/// `tests/trips.hex` is the file of the lesson "Parquet from the footer
/// up", as `xxd -p -c 32 trips.parquet` prints it.
#[test]
fn the_parquet_file_is_the_lesson_s() {
    let hex: String = include_str!("trips.hex").split_whitespace().collect();
    let written: String = lesson_file().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(written.len(), 2 * 1496);
    assert_eq!(written, hex);
}

#[test]
fn the_footer_is_found_and_read() {
    let file = lesson_file();
    assert_eq!(footer_length(&file[file.len() - 8..]), Ok(773));
    let (start, meta) = footer(&file).expect("a footer");
    assert_eq!(start, 715);
    assert_eq!(meta.int(1), Some(1));
    assert_eq!(meta.int(3), Some(16));
    assert_eq!(meta.list(2).len(), 6);
    assert_eq!(
        meta.text(6).as_deref(),
        Some("learn version 1.0.0 (build 0)")
    );
    let chunk = |row_group, column: &str, start, size| Chunk {
        row_group,
        column: column.to_owned(),
        start,
        size,
    };
    assert_eq!(
        chunks(&meta),
        [
            chunk(0, "trip_id", 4, 115),
            chunk(0, "started_at", 119, 115),
            chunk(0, "station", 234, 120),
            chunk(0, "fare_cents", 354, 65),
            chunk(0, "note", 419, 71),
            chunk(1, "trip_id", 490, 49),
            chunk(1, "started_at", 539, 49),
            chunk(1, "station", 588, 71),
            chunk(1, "fare_cents", 659, 33),
            chunk(1, "note", 692, 23),
        ]
    );
    // The chunks lie end to end, from the first magic number to the footer.
    let end = chunks(&meta).iter().fold(4, |at, chunk| {
        assert_eq!(chunk.start, at);
        at + chunk.size
    });
    assert_eq!(end, 715);

    let lines = dump(&file, &meta, Kind::FileMetaData, 0);
    assert_eq!(
        lines[0],
        "   715  15 02                       1 version = 1"
    );
    assert_eq!(
        lines[1],
        "   717  19 6c                       2 schema: a list of 6"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("9 data_page_offset = 331"))
    );
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with("11 dictionary_page_offset = 234"))
    );

    // A file that is cut short or is something else is refused.
    assert!(footer(&file[..file.len() - 1]).is_err());
    assert!(footer(b"PAR1 and nothing more").is_err());
    assert!(footer_length(b"12345678").is_err());
}

#[test]
fn a_page_header_reads_from_its_offset() {
    let file = lesson_file();
    // The dictionary page of `station` in the first row group.
    let mut reader = Reader::new(&file, 234);
    let header = reader.read_struct().expect("a page header");
    assert_eq!(header.int(1), Some(2));
    assert_eq!(header.int(3), Some(82));
    assert_eq!(reader.at, 249);
    assert_eq!(&file[253..269], b"Utrecht Centraal");
    // Its data page: a bit width of 2, then 12 indices in two groups.
    let mut reader = Reader::new(&file, 331);
    let header = reader.read_struct().expect("a page header");
    assert_eq!((header.int(1), header.int(3)), (Some(0), Some(6)));
    assert_eq!(hex(&file[reader.at..reader.at + 6]), "02 05 84 34 49 00");
    let indices = [0, 1, 0, 2, 0, 1, 3, 0, 1, 2, 0, 1];
    assert_eq!(hex(&hybrid_bytes(&indices, 2)), "05 84 34 49 00");
}

#[test]
fn the_table_is_the_same_every_time() {
    assert_eq!(trips(1_000, 7), trips(1_000, 7));
    assert_ne!(trips(1_000, 7), trips(1_000, 8));
    let table = trips(200_000, 2026);
    assert_eq!(
        String::from_utf8_lossy(&csv(&table[..1])),
        "trip_id,started_at,station,line,fare_cents,distance_km,card_type,note\n\
         48001,2026-12-08T06:00:02.059487Z,Delft,L10,645,25.0,personal,\n"
    );
    // The same bytes in two orders, and the text beside them.
    let by_column: usize = columns(&table).iter().map(|(_, b)| b.len()).sum();
    assert_eq!(rows(&table).len(), 12_828_193);
    assert_eq!(by_column, 12_828_193);
    assert_eq!(csv(&table).len(), 14_124_623);
    let stations: Vec<&str> = table.iter().map(|t| t.station).collect();
    assert_eq!(dictionary(&stations).0.len(), STATIONS.len());
    let ids: Vec<i64> = table.iter().map(|t| t.trip_id).collect();
    assert_eq!(delta(&ids).bytes().len(), 7_824);
}

#[test]
fn a_time_is_printed_as_a_date() {
    assert_eq!(stamp(SIX), "2026-12-08T06:00:00.000000Z");
    assert_eq!(stamp(0), "1970-01-01T00:00:00.000000Z");
    assert_eq!(stamp(-1), "1969-12-31T23:59:59.999999Z");
    assert_eq!(stamp(951_782_400_000_000), "2000-02-29T00:00:00.000000Z");
    assert_eq!(stamp(1_798_761_601_000_042), "2027-01-01T00:00:01.000042Z");
}
