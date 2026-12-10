//! Milestone 1: values, columns in Arrow's layout, batches, tables, and
//! the loader from CSV.
//!
//! Run with `cargo test --test m1_columns`.
//!
//! First the bitmap and the buffers, byte for byte; then batches and
//! tables cut at the edges of a batch; last the loader, with every way a
//! file can be wrong.

mod support;

use std::io::Cursor;

use query_engine::{
    BATCH_ROWS, Batch, Bitmap, Column, ColumnData, DataType, Error, Schema, Table, Value,
};
use support::{NULL, Row, boolean, float, int, schema, text};

#[test]
fn a_bitmap_is_arrows_bits_from_the_least_significant() {
    // Ten rows, rows 1 and 9 NULL: the example of the documentation.
    let mut bitmap = Bitmap::new();
    for i in 0..10 {
        bitmap.push(i != 1 && i != 9);
    }
    assert_eq!(bitmap.len(), 10);
    assert_eq!(bitmap.as_bytes(), [0b1111_1101, 0b0000_0001]);
    assert_eq!(bitmap.null_count(), 2);
    assert!(bitmap.get(0) && !bitmap.get(1) && bitmap.get(8) && !bitmap.get(9));

    bitmap.set(9, true);
    bitmap.set(0, false);
    assert_eq!(bitmap.as_bytes(), [0b1111_1100, 0b0000_0011]);
    assert_eq!(bitmap.null_count(), 2);
}

#[test]
fn a_bitmap_has_exactly_its_bytes_and_zero_padding() {
    assert!(Bitmap::new().is_empty());
    assert_eq!(Bitmap::new().as_bytes(), [] as [u8; 0]);
    assert_eq!(Bitmap::all_valid(0).as_bytes(), [] as [u8; 0]);
    assert_eq!(Bitmap::all_valid(1).as_bytes(), [0b0000_0001]);
    assert_eq!(Bitmap::all_valid(8).as_bytes(), [0xFF]);
    assert_eq!(
        Bitmap::all_valid(10).as_bytes(),
        [0xFF, 0b0000_0011],
        "the bits after the last row are 0"
    );
    assert_eq!(Bitmap::all_valid(1025).as_bytes().len(), 129);
    assert_eq!(Bitmap::all_valid(1025).null_count(), 0);

    let mut nulls = Bitmap::new();
    for _ in 0..9 {
        nulls.push(false);
    }
    assert_eq!(nulls.as_bytes(), [0, 0]);
    assert_eq!(nulls.null_count(), 9);
}

#[test]
fn and_keeps_the_rows_valid_in_both() {
    let make = |bits: &[bool]| {
        let mut b = Bitmap::new();
        bits.iter().for_each(|&v| b.push(v));
        b
    };
    let a = make(&[true, true, false, false, true, true, true, true, true]);
    let b = make(&[true, false, true, false, true, true, true, true, false]);
    let both = a.and(&b);
    assert_eq!(both.len(), 9);
    assert_eq!(both.as_bytes(), [0b1111_0001, 0]);
}

/// Whether `f` panics. A test first does the same thing right, outside
/// this, so that a `todo!` fails the test and does not pass for a panic.
fn panics(f: impl FnOnce() + std::panic::UnwindSafe) -> bool {
    std::panic::catch_unwind(f).is_err()
}

#[test]
fn a_bitmap_has_no_row_past_its_end() {
    let bitmap = Bitmap::all_valid(8);
    assert!(bitmap.get(7));
    assert!(panics(|| {
        bitmap.get(8);
    }));
}

#[test]
fn values_know_their_type() {
    assert_eq!(int(1).data_type(), Some(DataType::Int64));
    assert_eq!(float(1.5).data_type(), Some(DataType::Float64));
    assert_eq!(text("IC").data_type(), Some(DataType::Utf8));
    assert_eq!(boolean(true).data_type(), Some(DataType::Bool));
    assert_eq!(NULL.data_type(), None);
    assert!(NULL.is_null() && !int(0).is_null());
    assert_eq!(Value::from(3_i64), int(3));
    assert_eq!(Value::from("Gouda"), text("Gouda"));
}

#[test]
fn an_int64_column_is_a_vector_and_a_bitmap_with_zero_under_null() {
    let column =
        Column::from_values(DataType::Int64, &[int(250), NULL, int(-890), int(310)]).unwrap();
    assert_eq!(column.len(), 4);
    assert_eq!(column.data_type(), DataType::Int64);
    let ColumnData::Int64(values) = &column.data else {
        panic!("an Int64 column holds ColumnData::Int64");
    };
    assert_eq!(values, &[250, 0, -890, 310], "push writes 0 under a NULL");
    assert_eq!(column.validity.as_bytes(), [0b0000_1101]);
    assert!(column.is_valid(0) && !column.is_valid(1));
    assert_eq!(column.value(1), NULL);
    assert_eq!(column.value(2), int(-890));
}

#[test]
fn a_string_column_is_offsets_into_one_buffer() {
    let column = Column::from_values(
        DataType::Utf8,
        &[
            text("Utrecht"),
            NULL,
            text(""),
            text("Zwolle"),
            text("’s-Hertogenbosch"),
        ],
    )
    .unwrap();
    let ColumnData::Utf8 { offsets, bytes } = &column.data else {
        panic!("a Utf8 column holds ColumnData::Utf8");
    };
    assert_eq!(
        offsets,
        &[0, 7, 7, 7, 13, 13 + "’s-Hertogenbosch".len() as i32],
        "a NULL takes no bytes"
    );
    assert_eq!(bytes, "UtrechtZwolle’s-Hertogenbosch".as_bytes());
    assert_eq!(column.validity.as_bytes(), [0b0001_1101]);
    assert_eq!(column.utf8(3), "Zwolle");
    assert_eq!(column.value(2), text(""), "the empty string is a value");
    assert_eq!(column.value(1), NULL);
    assert_eq!(
        column.utf8(1),
        "",
        "the empty string under a NULL push wrote"
    );

    let empty = Column::new(DataType::Utf8);
    let ColumnData::Utf8 { offsets, .. } = &empty.data else {
        panic!("a Utf8 column holds ColumnData::Utf8");
    };
    assert_eq!(offsets, &[0], "offsets[0] is there even with no rows");
    assert!(empty.is_empty());
}

#[test]
fn float_and_bool_columns_write_zero_and_false_under_null() {
    let floats = Column::from_values(DataType::Float64, &[float(2.5), NULL]).unwrap();
    let ColumnData::Float64(f) = &floats.data else {
        panic!("Float64");
    };
    assert_eq!(f, &[2.5, 0.0]);
    let bools = Column::from_values(DataType::Bool, &[NULL, boolean(true)]).unwrap();
    let ColumnData::Bool(b) = &bools.data else {
        panic!("Bool");
    };
    assert_eq!(b, &[false, true]);
    assert_eq!(bools.validity.as_bytes(), [0b10]);
}

#[test]
fn a_value_of_another_type_is_refused_and_changes_nothing() {
    let mut column = Column::from_values(DataType::Int64, &[int(1)]).unwrap();
    assert!(matches!(column.push(&float(1.0)), Err(Error::Type(_))));
    assert!(matches!(column.push(&text("1")), Err(Error::Type(_))));
    assert_eq!(
        column.len(),
        1,
        "a refused push leaves the column as it was"
    );
    assert_eq!(column.validity.len(), 1);
    column.push(&NULL).unwrap();
    assert_eq!(column.len(), 2);
    assert!(matches!(
        Column::from_values(DataType::Utf8, &[text("a"), int(1)]),
        Err(Error::Type(_))
    ));
}

#[test]
fn take_gathers_rows_in_any_order_and_repeats() {
    let column = Column::from_values(
        DataType::Utf8,
        &[text("Gouda"), NULL, text("Edam"), text("")],
    )
    .unwrap();
    let taken = column.take(&[2, 2, 1, 0, 3]);
    let values: Vec<Value> = (0..taken.len()).map(|i| taken.value(i)).collect();
    assert_eq!(
        values,
        [text("Edam"), text("Edam"), NULL, text("Gouda"), text("")]
    );
    assert_eq!(taken.validity.as_bytes(), [0b0001_1011]);
    assert!(column.take(&[]).is_empty());

    let ints = Column::from_values(DataType::Int64, &[int(5), int(6), NULL, int(8)]).unwrap();
    let middle = ints.slice(1, 2);
    assert_eq!((middle.value(0), middle.value(1)), (int(6), NULL));
    assert_eq!(ints.slice(4, 0).len(), 0);
}

#[test]
fn a_batch_is_columns_of_one_length() {
    let batch = Batch::new(vec![
        Column::from_values(DataType::Int64, &[int(1), int(2), int(3)]).unwrap(),
        Column::from_values(DataType::Utf8, &[text("a"), NULL, text("c")]).unwrap(),
    ]);
    assert_eq!(batch.len(), 3);
    assert_eq!(batch.columns().len(), 2);
    assert_eq!(batch.row(1), [int(2), NULL]);
    let taken = batch.take(&[2, 0]);
    assert_eq!(
        (taken.row(0), taken.row(1)),
        (vec![int(3), text("c")], vec![int(1), text("a")])
    );
    let sliced = batch.slice(1, 2);
    assert_eq!(sliced.row(1), [int(3), text("c")]);
}

#[test]
fn a_batch_of_columns_of_different_lengths_or_none_is_refused() {
    let two = Column::from_values(DataType::Int64, &[int(1), int(2)]).unwrap();
    let one = Column::from_values(DataType::Int64, &[int(1)]).unwrap();
    assert_eq!(Batch::new(vec![two.clone(), two.clone()]).len(), 2);
    assert!(panics(|| {
        Batch::new(vec![two, one]);
    }));
    assert!(panics(|| {
        Batch::new(Vec::new());
    }));
}

fn two_columns() -> Schema {
    schema(&[("n", DataType::Int64), ("name", DataType::Utf8)])
}

fn numbered(n: usize) -> Vec<Row> {
    (0..n)
        .map(|i| {
            vec![
                int(i as i64),
                if i % 5 == 0 {
                    NULL
                } else {
                    text(&format!("s{i}"))
                },
            ]
        })
        .collect()
}

fn lengths(table: &Table) -> Vec<usize> {
    table.batches().iter().map(Batch::len).collect()
}

#[test]
fn rows_fill_batches_in_order_and_the_last_is_shorter() {
    let rows = numbered(2 * BATCH_ROWS + 1);
    let table = Table::from_rows(two_columns(), &rows, BATCH_ROWS).unwrap();
    assert_eq!(lengths(&table), [1024, 1024, 1]);
    assert_eq!(table.num_rows(), 2049);
    assert_eq!(table.rows(), rows);
    assert_eq!(table.schema(), &two_columns());

    let table = Table::from_rows(two_columns(), &rows[..5], 1).unwrap();
    assert_eq!(lengths(&table), [1; 5]);
    let table = Table::from_rows(two_columns(), &rows[..1024], 1023).unwrap();
    assert_eq!(lengths(&table), [1023, 1]);
    let empty = Table::from_rows(two_columns(), &[], 1024).unwrap();
    assert!(empty.batches().is_empty(), "an empty table has no batches");
    assert_eq!(empty.num_rows(), 0);
    assert!(empty.rows().is_empty());
}

#[test]
fn rows_of_the_wrong_shape_or_type_are_refused() {
    let wrong_type = vec![vec![text("1"), text("a")]];
    assert!(matches!(
        Table::from_rows(two_columns(), &wrong_type, 8),
        Err(Error::Type(_))
    ));
    let too_short = vec![vec![int(1)]];
    assert!(matches!(
        Table::from_rows(two_columns(), &too_short, 8),
        Err(Error::Type(_))
    ));
    let too_long = vec![vec![int(1), text("a"), int(2)]];
    assert!(matches!(
        Table::from_rows(two_columns(), &too_long, 8),
        Err(Error::Type(_))
    ));
}

#[test]
fn batches_of_1_to_batch_rows_rows_and_no_other_size() {
    assert_eq!(
        Table::from_rows(two_columns(), &numbered(3), BATCH_ROWS)
            .unwrap()
            .num_rows(),
        3
    );
    assert!(panics(|| {
        let _ = Table::from_rows(two_columns(), &numbered(3), BATCH_ROWS + 1);
    }));
    assert!(panics(|| {
        let _ = Table::from_rows(two_columns(), &numbered(3), 0);
    }));
}

#[test]
fn a_table_refuses_an_empty_batch_and_a_batch_of_other_types() {
    let good = Batch::new(vec![
        Column::from_values(DataType::Int64, &[int(1)]).unwrap(),
        Column::from_values(DataType::Utf8, &[text("a")]).unwrap(),
    ]);
    assert_eq!(Table::new(two_columns(), vec![good]).num_rows(), 1);
    assert!(panics(|| {
        let empty = Batch::new(vec![
            Column::new(DataType::Int64),
            Column::new(DataType::Utf8),
        ]);
        Table::new(two_columns(), vec![empty]);
    }));
    assert!(panics(|| {
        let batch = Batch::new(vec![
            Column::from_values(DataType::Utf8, &[text("1")]).unwrap(),
            Column::from_values(DataType::Utf8, &[text("a")]).unwrap(),
        ]);
        Table::new(two_columns(), vec![batch]);
    }));
    assert!(panics(|| {
        let long = Column::from_values(DataType::Int64, &vec![int(1); BATCH_ROWS + 1]).unwrap();
        let names = Column::from_values(DataType::Utf8, &vec![text("a"); BATCH_ROWS + 1]).unwrap();
        Table::new(two_columns(), vec![Batch::new(vec![long, names])]);
    }));
}

#[test]
fn rebatching_keeps_the_rows_and_cuts_them_again() {
    let rows = numbered(3000);
    let table = Table::from_rows(two_columns(), &rows, 7).unwrap();
    for (size, expected) in [
        (1024, vec![1024, 1024, 952]),
        (1023, vec![1023, 1023, 954]),
        (1000, vec![1000, 1000, 1000]),
    ] {
        let again = table.rebatch(size);
        assert_eq!(lengths(&again), expected, "batches of {size}");
        assert_eq!(again.rows(), rows, "batches of {size}");
    }
    let ones = table.rebatch(1);
    assert_eq!(ones.batches().len(), 3000);
    assert_eq!(ones.rows(), rows);
    let empty = Table::from_rows(two_columns(), &[], 7).unwrap();
    assert!(empty.rebatch(3).batches().is_empty());
}

#[test]
fn a_schema_finds_its_columns_by_name() {
    let s = two_columns();
    assert_eq!(s.index_of("name"), Some(1));
    assert_eq!(s.index_of("province"), None);
    assert_eq!(s.index("n").unwrap(), 0);
    assert!(matches!(s.index("province"), Err(Error::UnknownColumn(n)) if n == "province"));
}

fn stations() -> Schema {
    schema(&[
        ("station_id", DataType::Int64),
        ("name", DataType::Utf8),
        ("lat", DataType::Float64),
        ("open", DataType::Bool),
    ])
}

fn csv(text: &str, batch_rows: usize) -> Result<Table, Error> {
    Table::read_csv(
        Cursor::new(text.as_bytes().to_vec()),
        stations(),
        batch_rows,
    )
}

fn line_of(result: Result<Table, Error>) -> usize {
    match result {
        Err(Error::Csv { line, .. }) => line,
        Err(other) => panic!("a CSV error was expected, not {other:?}"),
        Ok(_) => panic!("the file was read, and should not have been"),
    }
}

#[test]
fn a_csv_file_is_read_into_batches_with_empty_fields_null() {
    let file = "station_id,name,lat,open
1,Utrecht Centraal,52.089,true
2,,52.37,false
3,Zwolle,,
,Gouda,52.017,true
";
    let table = csv(file, 3).unwrap();
    assert_eq!(lengths(&table), [3, 1]);
    assert_eq!(
        table.rows(),
        [
            vec![
                int(1),
                text("Utrecht Centraal"),
                float(52.089),
                boolean(true)
            ],
            vec![int(2), NULL, float(52.37), boolean(false)],
            vec![int(3), text("Zwolle"), NULL, NULL],
            vec![NULL, text("Gouda"), float(52.017), boolean(true)],
        ]
    );
}

#[test]
fn a_csv_file_may_end_its_lines_with_crlf_and_have_no_rows() {
    let table = csv("station_id,name,lat,open\r\n1,Hoorn,52.6,true\r\n", 1024).unwrap();
    assert_eq!(
        table.rows(),
        [vec![int(1), text("Hoorn"), float(52.6), boolean(true)]]
    );
    let header_only = csv("station_id,name,lat,open\n", 1024).unwrap();
    assert!(header_only.batches().is_empty());
}

#[test]
fn a_csv_header_must_be_the_schemas_names() {
    // The right header first, which reads through your `from_rows`.
    let right = csv("station_id,name,lat,open\n1,a,2.0,true\n", 8).unwrap();
    assert_eq!(right.num_rows(), 1);
    assert_eq!(line_of(csv("", 8)), 1, "no header at all");
    assert_eq!(line_of(csv("station_id,name,lat\n1,a,2.0\n", 8)), 1);
    assert_eq!(line_of(csv("name,station_id,lat,open\n", 8)), 1, "in order");
    assert_eq!(line_of(csv("Station_id,name,lat,open\n", 8)), 1);
}

#[test]
fn a_bad_csv_line_is_named_by_its_number() {
    let header = "station_id,name,lat,open\n";
    let good = "1,a,1.5,true\n";
    // The good lines alone read, through your `from_rows`; a bad line
    // after them is still found, in a batch of one row or of eight.
    let read = csv(&format!("{header}{good}{good}"), 1).unwrap();
    assert_eq!(read.batches().len(), 2);
    assert_eq!(
        line_of(csv(&format!("{header}{good}{good}x,a,1.5,true\n"), 1)),
        4
    );
    assert_eq!(
        line_of(csv(&format!("{header}{good}1,a,1.5\n"), 8)),
        3,
        "a field short"
    );
    assert_eq!(
        line_of(csv(&format!("{header}{good}{good}1,a,1.5,true,\n"), 8)),
        4,
        "a field more"
    );
    assert_eq!(
        line_of(csv(&format!("{header}x,a,1.5,true\n"), 8)),
        2,
        "not an Int64"
    );
    assert_eq!(
        line_of(csv(&format!("{header}1.0,a,1.5,true\n"), 8)),
        2,
        "not an Int64 either"
    );
    assert_eq!(
        line_of(csv(&format!("{header}1,a,north,true\n"), 8)),
        2,
        "not a Float64"
    );
    assert_eq!(
        line_of(csv(&format!("{header}1,a,1.5,TRUE\n"), 8)),
        2,
        "true or false only"
    );
    assert_eq!(line_of(csv(&format!("{header}1,a,1.5,yes\n"), 8)), 2);
    assert_eq!(
        line_of(csv(&format!("{header}{good}\n"), 8)),
        3,
        "a blank line is a row of one empty field"
    );
    assert_eq!(
        line_of(csv(
            &format!("{header}1,\"Den Haag, Centraal\",1.5,true\n"),
            8
        )),
        2,
        "there is no quoting, so a comma always splits"
    );
}
