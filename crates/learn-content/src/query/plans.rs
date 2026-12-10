//! Lesson 1: from SQL to a logical plan.
//!
//! Its figures run on one small data set (five stations, four cards, ten
//! trips) with a small engine of their own, so that every row count they
//! show is computed: a plan as an indented tree with the rows each
//! operator hands on and its output table; the clauses of a SELECT stepped
//! in the order they are applied; a predicate put together from pieces
//! and judged TRUE, FALSE or UNKNOWN for every row; and a chain of PySpark
//! calls whose lines can be moved, with the plan and the result they give.

use std::cmp::Ordering;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![plans()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "plan-tree" => Box::new(Tree::new(spec)),
        "plan-order" => Box::new(Order::new(spec)),
        "plan-null" => Box::new(Nulls::new(spec)),
        "plan-frame" => Box::new(Frame::new(spec)),
        _ => return None,
    })
}

fn plans() -> Lesson {
    Lesson::new("query", "plans", "From SQL to a logical plan", 24)
        .summary("Turn a SQL query or a chain of PySpark calls into its tree of operators, count the rows every operator hands on, and say where the order of the clauses, a NULL or a subquery changes the result.")
        .text(
            "You write SQL every day, and it is an odd language to program in: a query says **what** you want and nothing about **how** to get it.

```sql
SELECT s.province, sum(t.fare_cents) AS fares
FROM trips t
JOIN stations s ON s.station_id = t.station_id
WHERE t.started_at >= '2026-12-01'
  AND t.started_at <  '2027-01-01'
GROUP BY s.province;
```

This course keeps the check-ins of the last one, now as three tables:

```
trips(trip_id, card_id, station_id, started_at, line, fare_cents, distance_km)
stations(station_id, name, city, province)
cards(card_id, card_type, issued_on)
```

`trips` has 1 000 000 000 rows for a year, `stations` about 400 and `cards` some millions. The query asks for the fares of December by province. It does not say which table to read first, whether to filter before the join or after it, how to find the station of a trip, or how many cores to use. On a billion rows those choices decide between seconds and hours, and the engine makes every one of them.

Its first job is to turn the text into a **plan**: a tree of **operators**, each of which takes one or two tables in and hands one table on. Every engine gets there in the same steps:

1. **Parse.** The text becomes a syntax tree. Only the grammar is checked: the parser does not know which tables exist.
2. **Bind** (Spark says *analyse*). Every name is looked up in the **catalogue**, the engine's list of tables with their columns and types. `trips` becomes a table that exists, `t.fare_cents` a column of it with a type, `sum` a function that takes that type.
3. **Logical plan.** The bound query becomes a tree of operators that says what to compute: scan, filter, join, aggregate.
4. **Optimise.** The tree is rewritten into one that returns the same result and costs less.
5. **Physical plan.** Every operator gets an algorithm: a hash join or a sort-merge join, a scan of these files for these columns.
6. **Execute.**

The step that refuses a query tells you how far it got. Spark (4.3) names its errors, and each name belongs to one step:

- `PARSE_SYNTAX_ERROR`, *Syntax error at or near …*: the parser.
- `TABLE_OR_VIEW_NOT_FOUND` and `UNRESOLVED_COLUMN`, *A column, variable, or function parameter with name … cannot be resolved*: the binder.
- `DIVIDE_BY_ZERO` and `CAST_INVALID_INPUT`: execution, on the row that holds the zero or the malformed text. (Both are raised because `spark.sql.ansi.enabled` is true, its default in 4.3; with it false, the row gets a NULL instead.)

SQLite draws the same line. It parses and binds in one step and calls both a parse error:

```
sqlite> SELEC 1;
Parse error: near \"SELEC\": syntax error
  SELEC 1;
  ^--- error here
sqlite> SELECT nope;
Parse error: no such column: nope
  SELECT nope;
         ^--- error here
sqlite> SELECT abs(-9223372036854775807 - 1);
Runtime error: integer overflow
```",
        )
        .choice(
            "stage",
            "Two jobs read the same table of a billion rows. One fails with `UNRESOLVED_COLUMN`. The other fails with `DIVIDE_BY_ZERO`. What can you say about when each failed?",
            &[
                "Both failed at once: an engine checks a query completely before it reads anything",
                "The first failed at once, before a row was read. The second failed while rows were being read, and may have run for a long time first",
                "The first failed while rows were being read, because a column is only looked for in the files. The second failed at once",
                "Neither can be placed: both are found by the optimiser while it rewrites the plan",
            ],
            1,
            "A name that cannot be resolved is the binder's finding. The binder works from the catalogue, the list of tables and columns, and that is all it needs: no file is opened, so the error arrives in a moment whatever the size of the table.

Whether a divisor is zero depends on the values in the rows. No step before execution has seen a row, so only execution can find it, on the row that holds the zero. If that row is in the last file, the job fails after reading nearly everything.

This is why a typing mistake in a query costs you seconds and bad data costs you an hour, and why it pays to let the binder check as much as it can: types in the schema, not strings to cast in the query.",
        )
        .text(
            "A logical plan is built from a handful of operators. Each takes tables in and hands a table on, so they stack in any combination:

- **Scan**: a leaf. It hands on the rows of a stored table.
- **Filter** (the textbooks say *selection*): keeps the rows for which a predicate is true. The same columns, and at most the rows that came in.
- **Project** (*projection*): computes the output columns of each row. It picks columns, renames them, calculates new ones. The same number of rows, other columns.
- **Join**: two inputs. It pairs each row of one with the rows of the other that satisfy a condition, and hands on the pairs: anything from no row to every pair there is.
- **Aggregate**: one row out for each distinct value of the grouping columns, with a sum, a count or another aggregate over the rows of the group.
- **Sort**: the same rows, in an order.
- **Limit**: the first n rows of its input.
- **Union**: two inputs with the same columns, and all rows of both.

Data flows from the leaves to the root. The scans read, every operator works on what its inputs hand up, and the output of the root is the result. This is the query above as it was written, before an optimiser has touched it:

```
Aggregate  by province: sum(fare_cents) AS fares
+- Filter  started_at >= '2026-12-01'
   +- Join  on station_id
      :- Scan trips
      +- Scan stations
```

Engines print a plan this way: the root first, and the inputs of each operator indented under it. (Spark marks the last input of an operator with `+-` and those before it with `:-`.) So a plan is read from the bottom up.

To have something to count, here is a corner of the network that fits in your head: five stations on the line from Zwolle to Groningen, four cards and ten trips, with fewer columns than the real tables. `fare_cents` is NULL where the fare is not known yet, and `card_id` is NULL for a trip that was paid without a card of ours. The table ends on 6 December, so from here on the filter needs only its lower bound. Paste it into `sqlite3` on your server and follow along: every SQLite result in this lesson was run there, on SQLite 3.46. SQLite has no date type, and ISO dates compare correctly as text.

```sql
CREATE TABLE stations (station_id INTEGER PRIMARY KEY, name TEXT, province TEXT);
CREATE TABLE cards (card_id INTEGER PRIMARY KEY, card_type TEXT, issued_on TEXT);
CREATE TABLE trips (trip_id INTEGER PRIMARY KEY, card_id INTEGER,
                    station_id INTEGER, started_at TEXT, fare_cents INTEGER);
INSERT INTO stations VALUES
  (1, 'Zwolle', 'Overijssel'), (2, 'Meppel', 'Drenthe'), (3, 'Assen', 'Drenthe'),
  (4, 'Haren', 'Groningen'), (5, 'Beilen', 'Drenthe');
INSERT INTO cards VALUES
  (10, 'adult', '2024-03-01'), (11, 'student', '2026-09-01'),
  (12, 'adult', '2026-02-10'), (13, 'senior', '2025-06-15');
INSERT INTO trips VALUES   -- trip, card, station, started_at, fare_cents
  ( 1,   10, 1, '2026-11-29',  520),
  ( 2,   11, 3, '2026-11-30',  310),
  ( 3,   10, 1, '2026-12-01',  520),
  ( 4, NULL, 3, '2026-12-01',  450),
  ( 5,   11, 3, '2026-12-02',  310),
  ( 6,   12, 4, '2026-12-02', NULL),
  ( 7,   12, 1, '2026-12-03',  780),
  ( 8,   11, 2, '2026-12-04',  260),
  ( 9, NULL, 4, '2026-12-05',  640),
  (10,   10, 3, '2026-12-06', NULL);
```",
        )
        .number(
            "edges",
            "Run the plan above on the small tables. Every trip has exactly one station, so the join hands on 10 rows. Add up the rows that the five operators hand on: the two scans, the join, the filter and the aggregate.",
            36.0,
            "rows",
            "10 + 5 + 10 + 8 + 3 = 36.

The scans hand on what is stored: 10 trips and 5 stations. The join hands on 10 rows, one for each trip with its station beside it. Beilen, where no trip started, finds no partner and is in none of them. The filter drops trips 1 and 2, which are from November, and hands on 8. Those 8 lie in three provinces, so the aggregate hands on 3 rows.

That sum is a first measure of what a plan costs: every row handed on is a row that some operator has to touch. On the real tables the same tree joins a billion trips to their stations and then throws 11 in every 12 away, because December is 31 days of 365: about 85 million trips. The next lesson asks whether another tree returns the same result with a smaller sum.",
        )
        .hint("Go up the tree. Which trips does the filter drop? In how many provinces do the others lie?")
        .figure(
            fig("plan-tree"),
            "Four queries as plans, run on the small tables. Each line is an operator, with the rows it hands to the operator above it at the right. Press an operator to see the table it hands on. Start at the scans and read upwards, then try the other queries.",
        )
        .goal(
            "beilen",
            "This is the plan for the two stations with the most trips. Beilen is one of the five rows of `stations`. Reading upwards from the scans, press the first operator above `Scan stations` whose output has no Beilen in it.",
            fig("plan-tree").set("query", "busiest"),
            "query=busiest&node=join",
            "The join. `Scan stations` hands on all five stations, and the join hands on one row for each pair of a trip and its station. No trip started at Beilen, so no pair holds it, and everything above the join never hears of the station.

An inner join is also a filter: it drops the rows that find no partner. That is why this query can never report a station with zero trips, however the rest is written. To keep Beilen, the join has to start from `stations` and be a `LEFT JOIN`, which hands on a row without a partner anyway, with NULL in the columns of the other side.",
        )
        .hint("Press Scan stations, then the operator above it, and look for Beilen in the two tables.")
        .text(
            "A SELECT is written in one order and means another. You write the select list first, yet in the plan above the province and its sum are produced last, at the root.

SQL defines a query *as if* its clauses were applied one after another, each to the table that the clause before it left behind. That order is the order of the operators from the leaves to the root, and it is not the order on the page.

You can work it out from what each clause needs. A clause can only use what exists when its turn comes: `HAVING` tests groups, so there must be groups; a sort on a name from the select list needs the select list to have run.",
        )
        .order(
            "logical",
            "Put the clauses of a SELECT in the order in which they are applied.",
            &[
                "FROM and the joins: build the input table",
                "WHERE: drop rows",
                "GROUP BY: form the groups and compute their aggregates",
                "HAVING: drop groups",
                "SELECT: compute the output columns and name them",
                "ORDER BY: sort",
                "LIMIT: keep the first rows",
            ],
            "`FROM` comes first, because there is nothing to work on before the input exists. `WHERE` filters single rows, so it runs before any group is formed. `GROUP BY` then turns the rows that are left into one row for each group, and `HAVING` filters those.

The select list, which you write first, runs fifth: only now are the output columns computed and given their names. `ORDER BY` runs after it, which is why it may sort on one of those names, and `LIMIT` cuts last, since the first rows of a sorted result can only be taken once it is sorted.",
        )
        .hint("Three of them filter: one drops rows, one drops groups, one drops rows of the result. Each needs the thing it drops to exist.")
        .figure(
            fig("plan-order"),
            "The clauses in the order they are written, each numbered with its turn, and the working table after the step you are on. Press Next step, or press a clause. A row that a step drops is shown once more, greyed and marked, before it is gone. Then write the test on `count(*)` in WHERE and step again.",
        )
        .goal(
            "vanish",
            "Station 2 is Meppel. Step the query to the clause that removes Meppel from the working table.",
            fig("plan-order"),
            "step=having&in=having",
            "`HAVING`, the fourth step. Meppel's one December trip, trip 8, passes `WHERE`. `GROUP BY` makes it a group of its own with `count(*)` = 1, and `HAVING count(*) >= 2` drops that group.

So a row can leave a query in three places: as a row in `WHERE`, as a group in `HAVING`, as a row of the result in `LIMIT`. Station 4 leaves only at `LIMIT`. They are not the same price. What `WHERE` drops never reaches the aggregation; what `HAVING` drops was grouped and summed first.

With the test written in `WHERE`, the query stops at step 2 without reading a row: the binder finds `count(*)` in a place where no groups exist yet.",
        )
        .hint("Meppel has one trip in December. Which clause asks for at least two?")
        .text(
            "The full order has two more steps than the figure:

1. `FROM` and the joins
2. `WHERE`
3. `GROUP BY`, and the aggregates of each group
4. `HAVING`
5. window functions
6. the `SELECT` list
7. `DISTINCT`
8. `ORDER BY`
9. `LIMIT`

It explains rules that look arbitrary until you see it:

- **`WHERE` cannot use an aggregate.** `WHERE count(*) >= 2` asks about groups a step before there are any. SQLite answers `Parse error: misuse of aggregate: count()` (without a GROUP BY it says `misuse of aggregate function count()`), DuckDB (2.0) `WHERE clause cannot contain aggregates!`, and Spark has an error for exactly this, `INVALID_WHERE_CONDITION`.
- **`HAVING` can**, because it runs after the groups were made.
- **`WHERE` cannot use a name from the select list.** In `SELECT fare_cents / 100.0 AS euros … WHERE euros > 6` the name is used four steps before it exists. PostgreSQL's manual (19) says so: an output column's name can be used in `ORDER BY` and `GROUP BY`, but not in `WHERE` or `HAVING`, where you must write out the expression. SQLite and DuckDB accept it as a convenience, and that changes nothing about the order: they put the expression in the place of the name and filter in step 2 as always.
- **`ORDER BY` can use the new names**, because it runs after the select list.
- **A window function cannot be filtered in `WHERE` or `HAVING`**, since it is computed after both. To keep the first trip of every station you number the trips with `row_number() OVER (PARTITION BY station_id ORDER BY started_at)` in a subquery and filter in the query around it. Spark SQL (4.3) and DuckDB also have `QUALIFY`, which in the words of Spark's reference filters rows after window functions have been evaluated.

Mind the words *as if*. The order defines the result, not the work: an engine may do the steps in any order that returns the same rows, and the next lesson is about the cases where it does.",
        )
        .number(
            "having",
            "On the small tables:

```sql
SELECT station_id, count(*) AS trips, sum(fare_cents) AS fares
FROM trips
GROUP BY station_id
HAVING count(*) >= 3
ORDER BY fares DESC;
```

What is `fares` in the last row of the result?",
            1070.0,
            "cents",
            "There is no `WHERE`, so all ten trips are grouped: station 1 has trips 1, 3 and 7, station 2 has trip 8, station 3 has trips 2, 4, 5 and 10, and station 4 has trips 6 and 9. `HAVING` keeps the groups with at least three trips, stations 1 and 3.

Station 1 sums to 520 + 520 + 780 = 1 820. Station 3 sums to 310 + 450 + 310 = 1 070: the fare of trip 10 is NULL, and `sum` skips a NULL. Sorted from high to low, the last row is station 3 with 1 070.

The two aggregates disagree about trip 10. `count(*)` counts rows, so it says 4 and the group passes `HAVING`. `sum(fare_cents)` and `count(fare_cents)` look at values and see three.",
        )
        .hint("Group all ten trips by station first. Then mind what sum does with a fare that is NULL.")
        .text(
            "Two properties of SQL's tables decide which plans may be rewritten into which. Both bite in daily work.

**A table is a bag, not a set.** In the relational algebra of the textbooks a relation is a set of rows, so no row occurs twice. A SQL table is a **bag** (a multiset): the same row may occur any number of times, and the operators keep duplicates unless they are told otherwise. `SELECT card_id FROM trips` returns 10 rows, though only three cards and NULL occur in them. That is what keeps a projection cheap: it never has to compare one row with another. `SELECT DISTINCT card_id` returns 4 rows and costs an operator of its own, an aggregate that groups on every column and computes nothing. Between two queries it is the same: `UNION ALL` of the `station_id` of `trips` and of `stations` hands on all 15 rows, and `UNION` removes duplicates and returns 5.

A bag has no order either. Without `ORDER BY` an engine returns the rows, in the words of PostgreSQL's manual, in whatever order the system finds fastest to produce, and a parallel engine may produce another order on every run. So a `LIMIT` without an `ORDER BY` returns *some* n rows.

**NULL, and a logic of three values.** NULL stands for a value that is not there. A comparison with NULL is neither true nor false but **UNKNOWN**: `fare_cents > 400` is UNKNOWN for a trip whose fare is NULL. So is `fare_cents = NULL`, for every row there is, which is why the test is written `fare_cents IS NULL`. The connectives treat UNKNOWN as a value that could be either:

```
NOT UNKNOWN         = UNKNOWN
UNKNOWN AND TRUE    = UNKNOWN       UNKNOWN AND FALSE = FALSE
UNKNOWN OR  FALSE   = UNKNOWN       UNKNOWN OR  TRUE  = TRUE
UNKNOWN AND UNKNOWN = UNKNOWN       UNKNOWN OR  UNKNOWN = UNKNOWN
```

`UNKNOWN AND FALSE` is FALSE because it would be false whatever the missing value was. `UNKNOWN AND TRUE` stays UNKNOWN because it could go either way.

The rule that matters for plans: **a filter keeps a row only when its predicate is TRUE.** UNKNOWN is dropped exactly like FALSE. The same holds for `HAVING` and for the condition of a join.",
        )
        .number(
            "nullrows",
            "The ten values of `fare_cents` are 520, 310, 520, 450, 310, NULL, 780, 260, 640 and NULL. How many rows does this return?

```sql
SELECT * FROM trips WHERE fare_cents <> 310;
```",
            6.0,
            "rows",
            "Eight fares are known, and two of them are 310, so the predicate is TRUE for 6 rows and FALSE for 2. For trips 6 and 10 it is UNKNOWN: a fare that is not there might be 310 or might not. A filter keeps a row only on TRUE, so 6 rows come back.

Now put the two halves together. `fare_cents = 310` returns 2 rows and `fare_cents <> 310` returns 6: a predicate and its opposite, and between them they return 8 of 10 rows. In ordinary logic a row is in one half or the other. With NULLs there is a third place, and a report that splits a table into 'is' and 'is not' loses the rows in it without any error.",
        )
        .hint("For which rows is the comparison neither true nor false, and what does a filter do with those?")
        .figure(
            fig("plan-null").set("a", "eqnull"),
            "The ten trips and a predicate put together from pieces. Every row shows what A, B and the whole predicate come to, and whether the filter keeps the row. Start with `fare_cents = NULL`. Pick `fare_cents <> 310` to see the 6 and the 2 of the last question. Then join two pieces with AND and with OR and find the rows where an UNKNOWN is absorbed, and put NOT in front.",
        )
        .goal(
            "notin",
            "A colleague wants the trips that were not paid with card 11. The list of cards comes from elsewhere and a NULL has slipped into it. Build a predicate with NOT in front that keeps no row at all, although the same predicate without the NOT keeps some.",
            fig("plan-null").set("a", "in1112"),
            "not=1&kept=0&inner_min=1",
            "`NOT (card_id IN (11, NULL))`. Without the NOT it keeps 3 rows, and with it none.

`card_id IN (11, NULL)` is short for `card_id = 11 OR card_id = NULL`. For a trip of card 11 that is TRUE OR UNKNOWN, which is TRUE. For any other trip it is FALSE OR UNKNOWN, or for the two trips without a card UNKNOWN OR UNKNOWN, which is UNKNOWN either way: the card might be the missing one. So the `IN` is TRUE for 3 rows, UNKNOWN for 7 and FALSE for none. NOT turns the 3 into FALSE and leaves the 7 UNKNOWN, and a filter keeps neither.

A `NOT IN` over a list that holds a NULL is never TRUE, whatever the row. The same happens with `fare_cents = NULL OR card_id = 10` under a NOT: one UNKNOWN that no FALSE can absorb is enough.",
        )
        .hint("NOT turns TRUE into FALSE and leaves UNKNOWN as it is. Look for a predicate that is never FALSE.")
        .text(
            "This is the best-known trap of SQL, and in real queries the list is a subquery. Which cards never travelled?

```sql
SELECT card_id FROM cards
WHERE card_id NOT IN (SELECT card_id FROM trips);
```

On the small tables this returns **no rows**, although card 13 has no trip. Trips 4 and 9 have a NULL `card_id`, so the list holds a NULL and the `NOT IN` is never TRUE. The form that says what you mean asks whether a matching row exists:

```sql
SELECT card_id FROM cards c
WHERE NOT EXISTS (SELECT 1 FROM trips t WHERE t.card_id = c.card_id);
```

It returns 13. `EXISTS` is TRUE or FALSE and never UNKNOWN: a row is there or it is not.

A subquery in a predicate reads like a loop: for each card, run the inner query. SQLite, a row store that joins by nested loops, does just that, and says so:

```
sqlite> EXPLAIN QUERY PLAN SELECT card_id FROM cards c
   ...> WHERE NOT EXISTS (SELECT 1 FROM trips t WHERE t.card_id = c.card_id);
QUERY PLAN
|--SCAN c
`--CORRELATED SCALAR SUBQUERY 1
   `--SCAN t
```

A scan of `trips` for every card is fine with four cards and hopeless with millions. An analytic engine turns the subquery into a join. This is DuckDB 2.0.1, from Python, on the same tables (`print(con.sql(\"EXPLAIN ...\").fetchall()[0][1])`):

```
╭─ Hash Join ──────────────────────────╮
│ Join Type: ANTI                      │
│ Conditions:                          │
│ card_id IS NOT DISTINCT FROM card_id │
│ ~1 row                               │
╰───────────────────┬──────────────────╯
                    ├─────────────────────────────────────╮
╭─ Seq Scan ────────┴──────────────────╮  ╭─ Seq Scan ────┴──────────────╮
│ Table: memory.main.cards             │  │ Table: memory.main.trips     │
│ Type: Sequential Scan                │  │ Type: Sequential Scan        │
│ Projections: card_id                 │  │ Projections: card_id         │
│ ~4 rows                              │  │ Filters: card_id IS NOT NULL │
╰──────────────────────────────────────╯  │ ~2 rows                      │
                                          ╰──────────────────────────────╯
```

One pass over each table, and a join whose type is ANTI. Standard SQL has no word for that kind of join, nor for its sibling, and you will meet both in every plan:

- A **semi join** hands on each row of its left input that has at least one match on the right: once, however many matches there are, and with the left columns only. `IN (subquery)` and `EXISTS` become semi joins.
- An **anti join** hands on each left row that has no match. `NOT EXISTS` becomes an anti join.
- `NOT IN` must return nothing as soon as the right side holds one NULL, so it needs a null-aware anti join, which leaves the engine fewer ways to run it. Spark's page on NULL semantics (4.3) says of `EXISTS` and `NOT EXISTS` that they are normally faster because they can be converted to semijoins / anti-semijoins without special provisions for null awareness. DuckDB 2.0 plans the `NOT IN` above as a *mark join*, which hands on every card with a mark that is TRUE, FALSE or NULL, under a filter on `NOT` of the mark.
- A **correlated scalar subquery**, one value computed for each outer row, becomes a **left outer join** with an aggregate: either the join followed by a grouping on the outer row's key, as below, or a join onto the subquery grouped by the column that ties it to the outer row, with the empty groups' count set back to 0:

```sql
SELECT s.name,
       (SELECT count(*) FROM trips t WHERE t.station_id = s.station_id) AS trips
FROM stations s;

-- the same result as a join
SELECT s.name, count(t.trip_id) AS trips
FROM stations s LEFT JOIN trips t ON t.station_id = s.station_id
GROUP BY s.station_id, s.name;
```

Both return Zwolle 3, Meppel 1, Assen 4, Haren 2 and Beilen 0. The outer join is what keeps Beilen. And the count is of `t.trip_id`, not of `*`: the padded row is a row, and `count(*)` gives Beilen 1.

In Spark SQL you can write the first two yourself, as `LEFT SEMI JOIN` and `LEFT ANTI JOIN`. The figure above has both: *New cards* and *No trips*.",
        )
        .number(
            "joinrows",
            "How many rows does this return on the small tables?

```sql
SELECT * FROM trips t JOIN cards c ON c.card_id = t.card_id;
```",
            8.0,
            "rows",
            "`card_id` is the key of `cards`, so a trip can match one card at most, and the join cannot return more rows than `trips` has: 10. It returns fewer. Trips 4 and 9 have a NULL `card_id`, and `c.card_id = NULL` is UNKNOWN for every card. A join condition, like a filter, pairs rows only on TRUE, so those two trips are in no row of the result: 10 − 2 = 8. Card 13, which has no trip, is in none either.

`trips LEFT JOIN cards` returns all 10, two of them padded with NULLs. And from the side of the stations: `stations LEFT JOIN trips` returns 11 rows, the 10 pairs and Beilen alone.

Counting rows through a join is the habit to form here: a join on the key of one side returns at most the rows of the other side, and a NULL key matches nothing.",
        )
        .hint("A trip matches at most one card. Which trips match none?")
        .with(fig("plan-tree").set("query", "new"))
        .text(
            r#"
A DataFrame is the same tree, built by hand. A DataFrame *is* a logical plan, and each PySpark method takes one and returns a new one with one more operator on top:

```python
from pyspark.sql import functions as F

fares = F.sum("fare_cents").alias("fares")
df = (trips
    .join(stations, "station_id")
    .where("started_at >= '2026-12-01'")
    .groupBy("province").agg(fares)
    .orderBy(F.desc("fares"))
    .limit(2))
```

When this cell has finished, nothing has been read. `join`, `where`, `agg`, `orderBy` and `limit` are **transformations**: they only build the tree. The plan is optimised and run when you call an **action**: `df.show()`, `df.collect()`, `df.count()`, a write. That is why a cell of twenty transformations returns at once and the `show()` under it takes ten minutes. It is also what lets the optimiser see the whole query and not one call at a time. `spark.sql("SELECT …")` returns the same kind of DataFrame, so SQL and method calls meet in one tree.

You can ask for that tree at every step of its way:

```python
df.explain(True)
```

This prints four plans, headed `== Parsed Logical Plan ==`, `== Analyzed Logical Plan ==`, `== Optimized Logical Plan ==` and `== Physical Plan ==`: steps 1, 2, 4 and 5 of the list this lesson began with. The page on `EXPLAIN` in Spark's SQL reference (4.3) shows them for the query `select k, sum(v) from values (1, 2), (1, 3) t(k, v) group by k`. The first three, as the page prints them (its example was written for an older version, and a current Spark differs in details such as the column ids and the quoting):

```
== Parsed Logical Plan ==
'Aggregate ['k], ['k, unresolvedalias('sum('v), None)]
+- 'SubqueryAlias `t`
   +- 'UnresolvedInlineTable [k, v], [List(1, 2), List(1, 3)]

== Analyzed Logical Plan ==
k: int, sum(v): bigint
Aggregate [k#47], [k#47, sum(cast(v#48 as bigint)) AS sum(v)#50L]
+- SubqueryAlias `t`
   +- LocalRelation [k#47, v#48]

== Optimized Logical Plan ==
Aggregate [k#47], [k#47, sum(cast(v#48 as bigint)) AS sum(v)#50L]
+- LocalRelation [k#47, v#48]
```

Read them against the steps. In the parsed plan every unresolved operator and column carries an apostrophe: `'k` and `'sum` are names nothing has looked up yet, which is all a parser can say. The analysed plan has looked them up. `k#47` is one particular column with an id, the types are known (`k: int, sum(v): bigint`), and a cast was added so that `sum` gets the type it takes. The optimised plan is one operator shorter.

The binder runs on DataFrames too. In classic PySpark every call is analysed as you make it, and `.where("started_att > 5")` fails on that line. Under Spark Connect, which Databricks uses for serverless compute, for Databricks Connect and for Python notebooks on standard compute from Runtime 14.3, the client only collects the calls, and the error arrives when the plan first goes to the server: at an action, or when you ask for `df.columns`, `df.schema` or `df.explain()`.
"#,
        )
        .figure(
            fig("plan-frame"),
            "The five calls and the plan they build, run on the small tables. Press a line and move it up or down: the tree is built again, run again, and its result is set beside that of the written order. The binder refuses some orders.",
        )
        .goal(
            "reorder",
            "Find an order of the five calls, other than the written one, that returns the same rows.",
            fig("plan-frame"),
            "same=1&moved=1",
            "Move `.where` above `.join`: filter first, then join.

The predicate uses `started_at` alone, a column of `trips`. An inner join neither changes that column nor invents trips, so a trip can be tested before it meets its station or after, and the same 8 rows reach the aggregate. The trees differ in what happens on the way: the join now takes 8 trips in where it took 10. On the real table that is about 85 million where it was a billion.

No other move survives. `.limit(2)` before `.orderBy` keeps two provinces that need not be the top two, and before `.groupBy` it keeps two trips. `.where` after `.agg` is refused, because `started_at` is gone by then, and `.orderBy` before `.agg` is refused, because `fares` does not exist yet. Of the 120 orders the binder refuses 110. Of the 10 that run, only these two agree.",
        )
        .hint("Which call uses a column that is there from the very first line, and would do the same work earlier?")
        .text(
            "What you just did by hand is the idea of an optimiser.

Two plans are **equivalent** when they return the same bag of rows for *every* possible content of the tables, not only for today's. Equivalences are laws, as in the algebra of numbers, where a × (b + c) = a × b + a × c whatever the numbers are. Some laws of plans:

- A filter that uses the columns of one input of an inner join may run below the join, on that input.
- Two filters in a row are one filter with `AND`, and their order does not matter.
- An inner join returns the same bag with its inputs swapped, and (A ⋈ B) ⋈ C is A ⋈ (B ⋈ C).
- A projection may drop a column early when nothing above it uses the column.

Because a law holds for every input, an engine can apply it without looking at the data: the tree is enough. That is what SQL's *what, not how* buys. You state a result, and the engine may run any tree that is equal to yours.

This lesson's fine print is the list of rewrites that look like laws and are not:

- A limit does not change places with a filter or a sort.
- Bags are not sets: `UNION` is not `UNION ALL`, and a `DISTINCT` cannot be added or dropped freely.
- Three values are not two: `NOT IN` is not `NOT EXISTS`, and a predicate and its opposite do not split a table.
- An outer join does not let every filter pass. The next lesson works out which.

Which of the equal trees is the cheap one does depend on the data, and most of this course is about that.",
        )
        .text(
            "**What you can do now**

- Name the steps from a SQL string to a result, and say from an error which step refused the query and whether a row was read.
- Draw the tree of scans, filters, projections, joins, aggregates, sorts and limits for a query, read a printed plan from the bottom up, and count the rows every operator hands on.
- Apply the clauses of a SELECT in their logical order, and explain from it what `WHERE`, `HAVING` and `ORDER BY` may name.
- Evaluate a predicate over NULLs in three values, and spot a `NOT IN` that can never be TRUE.
- Say which join a subquery becomes: semi, anti, or an outer join with an aggregate.
- Read a chain of PySpark calls as the same tree, and say which reorderings keep the result.

Next: the optimiser, which searches the trees that are equal to yours for a cheap one: pushdown, pruning and the order of the joins.",
        )
}

// What the figures share.

/// Whether `have` is `want`, a number.
fn is(want: &str, have: usize) -> bool {
    want.parse::<usize>() == Ok(have)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: usize) -> bool {
    want.parse::<usize>().is_ok_and(|w| have >= w)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: usize) -> bool {
    want.parse::<usize>().is_ok_and(|w| have <= w)
}

/// Whether a goal's "1" or "0" says what `have` is.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// "a", "a and b", "a, b and c".
fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

// The small engine the figures run on.

/// One cell of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Val {
    /// No value. It groups with itself and sorts before every value.
    Null,
    Int(i64),
    Text(&'static str),
}

impl Val {
    fn int(value: Option<i64>) -> Self {
        value.map_or(Self::Null, Self::Int)
    }

    /// As a result shows it.
    fn show(self) -> String {
        match self {
            Self::Null => "NULL".to_owned(),
            Self::Int(n) => n.to_string(),
            Self::Text(t) => t.to_owned(),
        }
    }

    /// As SQL writes it.
    fn literal(self) -> String {
        match self {
            Self::Text(t) => format!("'{t}'"),
            other => other.show(),
        }
    }

    /// SQL's comparison: nothing when either side is NULL.
    fn compare(self, other: Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => Some(a.cmp(&b)),
            (Self::Text(a), Self::Text(b)) => Some(a.cmp(b)),
            _ => None,
        }
    }
}

/// What a predicate comes to in SQL's logic of three values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Truth {
    True,
    False,
    Unknown,
}

impl Truth {
    fn of(known: Option<bool>) -> Self {
        match known {
            Some(true) => Self::True,
            Some(false) => Self::False,
            None => Self::Unknown,
        }
    }

    fn not(self) -> Self {
        match self {
            Self::True => Self::False,
            Self::False => Self::True,
            Self::Unknown => Self::Unknown,
        }
    }

    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::False, _) | (_, Self::False) => Self::False,
            (Self::True, Self::True) => Self::True,
            _ => Self::Unknown,
        }
    }

    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::True, _) | (_, Self::True) => Self::True,
            (Self::False, Self::False) => Self::False,
            _ => Self::Unknown,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::True => "TRUE",
            Self::False => "FALSE",
            Self::Unknown => "UNKNOWN",
        }
    }
}

/// A bag of rows with named columns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Table {
    cols: Vec<&'static str>,
    rows: Vec<Vec<Val>>,
}

impl Table {
    fn at(&self, col: &str) -> Option<usize> {
        self.cols.iter().position(|c| *c == col)
    }
}

/// A trip: trip, card, station, the day it started, the fare in cents.
type Trip = (i64, Option<i64>, i64, &'static str, Option<i64>);

/// The trips.
const TRIPS: [Trip; 10] = [
    (1, Some(10), 1, "2026-11-29", Some(520)),
    (2, Some(11), 3, "2026-11-30", Some(310)),
    (3, Some(10), 1, "2026-12-01", Some(520)),
    (4, None, 3, "2026-12-01", Some(450)),
    (5, Some(11), 3, "2026-12-02", Some(310)),
    (6, Some(12), 4, "2026-12-02", None),
    (7, Some(12), 1, "2026-12-03", Some(780)),
    (8, Some(11), 2, "2026-12-04", Some(260)),
    (9, None, 4, "2026-12-05", Some(640)),
    (10, Some(10), 3, "2026-12-06", None),
];

/// The stations: id, name, province. No trip started at Beilen.
const STATIONS: [(i64, &str, &str); 5] = [
    (1, "Zwolle", "Overijssel"),
    (2, "Meppel", "Drenthe"),
    (3, "Assen", "Drenthe"),
    (4, "Haren", "Groningen"),
    (5, "Beilen", "Drenthe"),
];

/// The cards: id, type, the day of issue. Card 13 never travelled.
const CARDS: [(i64, &str, &str); 4] = [
    (10, "adult", "2024-03-01"),
    (11, "student", "2026-09-01"),
    (12, "adult", "2026-02-10"),
    (13, "senior", "2025-06-15"),
];

/// A table as it is stored.
fn stored(name: &str) -> Table {
    match name {
        "trips" => Table {
            cols: vec![
                "trip_id",
                "card_id",
                "station_id",
                "started_at",
                "fare_cents",
            ],
            rows: TRIPS
                .iter()
                .map(|(trip, card, station, day, fare)| {
                    vec![
                        Val::Int(*trip),
                        Val::int(*card),
                        Val::Int(*station),
                        Val::Text(day),
                        Val::int(*fare),
                    ]
                })
                .collect(),
        },
        "stations" => Table {
            cols: vec!["station_id", "name", "province"],
            rows: STATIONS
                .iter()
                .map(|(id, name, province)| {
                    vec![Val::Int(*id), Val::Text(name), Val::Text(province)]
                })
                .collect(),
        },
        "cards" => Table {
            cols: vec!["card_id", "card_type", "issued_on"],
            rows: CARDS
                .iter()
                .map(|(id, kind, day)| vec![Val::Int(*id), Val::Text(kind), Val::Text(day)])
                .collect(),
        },
        _ => Table::default(),
    }
}

/// How a column is compared with a literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cmp {
    Eq,
    Ne,
    Gt,
    Ge,
}

impl Cmp {
    fn sign(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ne => "<>",
            Self::Gt => ">",
            Self::Ge => ">=",
        }
    }

    fn holds(self, order: Ordering) -> bool {
        match self {
            Self::Eq => order == Ordering::Equal,
            Self::Ne => order != Ordering::Equal,
            Self::Gt => order == Ordering::Greater,
            Self::Ge => order != Ordering::Less,
        }
    }
}

/// A predicate over one row.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pred {
    Cmp(&'static str, Cmp, Val),
    IsNull(&'static str),
    In(&'static str, Vec<Val>),
    Not(Box<Pred>),
    And(Box<Pred>, Box<Pred>),
    Or(Box<Pred>, Box<Pred>),
}

impl Pred {
    fn sql(&self) -> String {
        match self {
            Self::Cmp(col, cmp, value) => format!("{col} {} {}", cmp.sign(), value.literal()),
            Self::IsNull(col) => format!("{col} IS NULL"),
            Self::In(col, list) => {
                let list: Vec<String> = list.iter().map(|v| v.literal()).collect();
                format!("{col} IN ({})", list.join(", "))
            }
            Self::Not(inner) => format!("NOT ({})", inner.sql()),
            Self::And(a, b) => format!("{} AND {}", a.sql(), b.sql()),
            Self::Or(a, b) => format!("{} OR {}", a.sql(), b.sql()),
        }
    }

    /// The columns it names.
    fn columns(&self) -> Vec<&'static str> {
        match self {
            Self::Cmp(col, ..) | Self::IsNull(col) | Self::In(col, _) => vec![col],
            Self::Not(inner) => inner.columns(),
            Self::And(a, b) | Self::Or(a, b) => {
                let mut all = a.columns();
                all.extend(b.columns());
                all
            }
        }
    }

    /// What it comes to for `row` of `table`.
    fn truth(&self, table: &Table, row: &[Val]) -> Truth {
        let cell = |col: &str| table.at(col).map_or(Val::Null, |at| row[at]);
        match self {
            Self::Cmp(col, cmp, value) => {
                Truth::of(cell(col).compare(*value).map(|order| cmp.holds(order)))
            }
            Self::IsNull(col) => Truth::of(Some(cell(col) == Val::Null)),
            // `x IN (a, b)` is `x = a OR x = b`.
            Self::In(col, list) => list.iter().fold(Truth::False, |so_far, value| {
                so_far.or(Truth::of(
                    cell(col).compare(*value).map(|o| o == Ordering::Equal),
                ))
            }),
            Self::Not(inner) => inner.truth(table, row).not(),
            Self::And(a, b) => a.truth(table, row).and(b.truth(table, row)),
            Self::Or(a, b) => a.truth(table, row).or(b.truth(table, row)),
        }
    }
}

/// An aggregate with the name of its output column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Agg {
    /// `count(*)`.
    Count(&'static str),
    /// `sum` of a column.
    Sum(&'static str, &'static str),
}

impl Agg {
    fn alias(self) -> &'static str {
        match self {
            Self::Count(alias) | Self::Sum(_, alias) => alias,
        }
    }

    fn sql(self) -> String {
        let call = match self {
            Self::Count(_) => "count(*)".to_owned(),
            Self::Sum(col, _) => format!("sum({col})"),
        };
        if call == self.alias() {
            call
        } else {
            format!("{call} AS {}", self.alias())
        }
    }
}

/// Which rows of the left input a join hands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Each pair that matches, with the columns of both sides.
    Inner,
    /// Each left row with at least one match, once.
    Semi,
    /// Each left row with no match.
    Anti,
}

/// What the binder says when an operator names a column its input lacks.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Unbound {
    operator: &'static str,
    column: &'static str,
    have: Vec<&'static str>,
}

/// Where `col` is in `table`, for `operator`.
fn need(operator: &'static str, table: &Table, col: &'static str) -> Result<usize, Unbound> {
    table.at(col).ok_or_else(|| Unbound {
        operator,
        column: col,
        have: table.cols.clone(),
    })
}

/// The rows of `input` for which `pred` is TRUE.
fn filter(input: &Table, pred: &Pred) -> Result<Table, Unbound> {
    for col in pred.columns() {
        need("Filter", input, col)?;
    }
    Ok(Table {
        cols: input.cols.clone(),
        rows: input
            .rows
            .iter()
            .filter(|row| pred.truth(input, row) == Truth::True)
            .cloned()
            .collect(),
    })
}

/// The columns `cols` of every row of `input`.
fn project(input: &Table, cols: &[&'static str]) -> Result<Table, Unbound> {
    let places = cols
        .iter()
        .map(|col| need("Project", input, col))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Table {
        cols: cols.to_vec(),
        rows: input
            .rows
            .iter()
            .map(|row| places.iter().map(|at| row[*at]).collect())
            .collect(),
    })
}

/// `left` joined to `right` where their `key` columns are equal. An inner
/// join hands the key on once.
fn join(left: &Table, right: &Table, key: &'static str, kind: Kind) -> Result<Table, Unbound> {
    let name = match kind {
        Kind::Inner => "Join",
        Kind::Semi => "Semi join",
        Kind::Anti => "Anti join",
    };
    let (l, r) = (need(name, left, key)?, need(name, right, key)?);
    let matches = |row: &[Val]| -> Vec<&Vec<Val>> {
        right
            .rows
            .iter()
            .filter(|other| row[l].compare(other[r]) == Some(Ordering::Equal))
            .collect()
    };
    let mut out = Table {
        cols: left.cols.clone(),
        rows: Vec::new(),
    };
    if kind == Kind::Inner {
        out.cols
            .extend(right.cols.iter().copied().filter(|c| *c != key));
    }
    for row in &left.rows {
        let found = matches(row);
        match kind {
            Kind::Inner => {
                for other in found {
                    let mut pair = row.clone();
                    pair.extend(
                        other
                            .iter()
                            .enumerate()
                            .filter(|(at, _)| *at != r)
                            .map(|(_, v)| *v),
                    );
                    out.rows.push(pair);
                }
            }
            Kind::Semi if !found.is_empty() => out.rows.push(row.clone()),
            Kind::Anti if found.is_empty() => out.rows.push(row.clone()),
            Kind::Semi | Kind::Anti => {}
        }
    }
    Ok(out)
}

/// One row for each value of `by`, in the order of the values, with `aggs`
/// over the rows that share it.
fn aggregate(input: &Table, by: &'static str, aggs: &[Agg]) -> Result<Table, Unbound> {
    let key = need("Aggregate", input, by)?;
    let mut places = Vec::new();
    for agg in aggs {
        places.push(match agg {
            Agg::Count(_) => None,
            Agg::Sum(col, _) => Some(need("Aggregate", input, col)?),
        });
    }
    let mut keys: Vec<Val> = input.rows.iter().map(|row| row[key]).collect();
    keys.sort_unstable();
    keys.dedup();
    let mut cols = vec![by];
    cols.extend(aggs.iter().map(|agg| agg.alias()));
    let rows = keys
        .into_iter()
        .map(|value| {
            let group: Vec<&Vec<Val>> = input.rows.iter().filter(|r| r[key] == value).collect();
            let mut row = vec![value];
            for place in &places {
                row.push(match place {
                    None => Val::Int(group.len() as i64),
                    // A sum skips NULLs, and is NULL when nothing is left.
                    Some(at) => {
                        let known: Vec<i64> = group
                            .iter()
                            .filter_map(|r| match r[*at] {
                                Val::Int(n) => Some(n),
                                _ => None,
                            })
                            .collect();
                        if known.is_empty() {
                            Val::Null
                        } else {
                            Val::Int(known.iter().sum())
                        }
                    }
                });
            }
            row
        })
        .collect();
    Ok(Table { cols, rows })
}

/// The rows of `input` from the largest `col` to the smallest; rows that
/// tie keep their order.
fn sort_desc(input: &Table, col: &'static str) -> Result<Table, Unbound> {
    let at = need("Sort", input, col)?;
    let mut out = input.clone();
    out.rows.sort_by(|a, b| b[at].cmp(&a[at]));
    Ok(out)
}

/// The first `n` rows of `input`.
fn limit(input: &Table, n: usize) -> Table {
    Table {
        cols: input.cols.clone(),
        rows: input.rows.iter().take(n).cloned().collect(),
    }
}

/// A logical plan.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Plan {
    Scan(&'static str),
    Filter(Box<Plan>, Pred),
    Project(Box<Plan>, Vec<&'static str>),
    Join(Box<Plan>, Box<Plan>, &'static str, Kind),
    Aggregate(Box<Plan>, &'static str, Vec<Agg>),
    /// From the largest value of a column to the smallest.
    Sort(Box<Plan>, &'static str),
    Limit(Box<Plan>, usize),
}

/// An operator of a plan that was run.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    /// "Filter".
    name: &'static str,
    /// The name a goal uses: "filter".
    key: &'static str,
    /// What it filters on, joins on, groups by.
    detail: String,
    /// How far under the root it is.
    depth: usize,
    /// The operator it hands its rows to.
    parent: Option<usize>,
    /// The rows its inputs handed it.
    rows_in: usize,
    /// What it hands on.
    out: Table,
}

impl Plan {
    fn name(&self) -> &'static str {
        match self {
            Self::Scan(_) => "Scan",
            Self::Filter(..) => "Filter",
            Self::Project(..) => "Project",
            Self::Join(.., Kind::Inner) => "Join",
            Self::Join(.., Kind::Semi) => "Semi join",
            Self::Join(.., Kind::Anti) => "Anti join",
            Self::Aggregate(..) => "Aggregate",
            Self::Sort(..) => "Sort",
            Self::Limit(..) => "Limit",
        }
    }

    fn key(&self) -> &'static str {
        match self {
            Self::Scan(_) => "scan",
            Self::Filter(..) => "filter",
            Self::Project(..) => "project",
            Self::Join(.., Kind::Inner) => "join",
            Self::Join(.., Kind::Semi) => "semi",
            Self::Join(.., Kind::Anti) => "anti",
            Self::Aggregate(..) => "aggregate",
            Self::Sort(..) => "sort",
            Self::Limit(..) => "limit",
        }
    }

    fn detail(&self) -> String {
        match self {
            Self::Scan(table) => (*table).to_owned(),
            Self::Filter(_, pred) => pred.sql(),
            Self::Project(_, cols) => cols.join(", "),
            Self::Join(_, _, key, _) => format!("on {key}"),
            Self::Aggregate(_, by, aggs) => {
                let aggs: Vec<String> = aggs.iter().map(|agg| agg.sql()).collect();
                format!("by {by}: {}", aggs.join(", "))
            }
            Self::Sort(_, col) => format!("{col} DESC"),
            Self::Limit(_, n) => n.to_string(),
        }
    }

    fn inputs(&self) -> Vec<&Plan> {
        match self {
            Self::Scan(_) => Vec::new(),
            Self::Filter(input, _)
            | Self::Project(input, _)
            | Self::Aggregate(input, ..)
            | Self::Sort(input, _)
            | Self::Limit(input, _) => vec![input],
            Self::Join(left, right, ..) => vec![left, right],
        }
    }

    /// What the operator at the root hands on, given what its inputs did.
    fn apply(&self, inputs: &[Table]) -> Result<Table, Unbound> {
        let empty = Table::default();
        let first = inputs.first().unwrap_or(&empty);
        match self {
            Self::Scan(table) => Ok(stored(table)),
            Self::Filter(_, pred) => filter(first, pred),
            Self::Project(_, cols) => project(first, cols),
            Self::Join(_, _, key, kind) => join(first, inputs.get(1).unwrap_or(&empty), key, *kind),
            Self::Aggregate(_, by, aggs) => aggregate(first, by, aggs),
            Self::Sort(_, col) => sort_desc(first, col),
            Self::Limit(_, n) => Ok(limit(first, *n)),
        }
    }

    /// Binds and runs the plan. The operators come in the order a plan is
    /// printed: the root, then each of its inputs with all that is under
    /// it.
    fn run(&self) -> Result<Vec<Node>, Unbound> {
        let mut nodes = Vec::new();
        self.walk(0, None, &mut nodes)?;
        Ok(nodes)
    }

    fn walk(
        &self,
        depth: usize,
        parent: Option<usize>,
        nodes: &mut Vec<Node>,
    ) -> Result<usize, Unbound> {
        let at = nodes.len();
        nodes.push(Node {
            name: self.name(),
            key: self.key(),
            detail: self.detail(),
            depth,
            parent,
            rows_in: 0,
            out: Table::default(),
        });
        let mut inputs = Vec::new();
        for input in self.inputs() {
            let child = input.walk(depth + 1, Some(at), nodes)?;
            inputs.push(nodes[child].out.clone());
        }
        nodes[at].rows_in = inputs.iter().map(|table| table.rows.len()).sum();
        nodes[at].out = self.apply(&inputs)?;
        Ok(at)
    }
}

fn scan(table: &'static str) -> Box<Plan> {
    Box::new(Plan::Scan(table))
}

/// The filter of the running example: trips from 1 December on.
fn december() -> Pred {
    Pred::Cmp("started_at", Cmp::Ge, Val::Text("2026-12-01"))
}

// Drawing tables and trees.

/// The width of a character of `lf-tiny lf-mono` text.
const TINY: f64 = 5.7;
/// The width of a character of `lf-small lf-mono` text.
const SMALL: f64 = 6.6;
/// The width a character of bold `lf-small` text is given.
const BOLD: f64 = 6.95;

/// A table as it is drawn: every cell as text, and the rows a step has
/// just dropped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Shown {
    cols: Vec<String>,
    rows: Vec<Vec<String>>,
    faded: Vec<bool>,
}

impl Shown {
    fn of(table: &Table) -> Self {
        Self {
            cols: table.cols.iter().map(|c| (*c).to_owned()).collect(),
            rows: table
                .rows
                .iter()
                .map(|row| row.iter().map(|v| v.show()).collect())
                .collect(),
            faded: vec![false; table.rows.len()],
        }
    }

    /// The rows that were not dropped.
    fn left(&self) -> usize {
        self.faded.iter().filter(|gone| !**gone).count()
    }
}

/// Draws `shown` from `left`, its header just under `top`, in at most
/// `width` units, a row every `pitch`.
fn draw_rows(svg: &mut Svg, (left, top): (f64, f64), width: f64, pitch: f64, shown: &Shown) {
    let n = shown.cols.len();
    if n == 0 {
        return;
    }
    let longest = |col: usize| {
        shown
            .rows
            .iter()
            .map(|row| row[col].chars().count())
            .max()
            .unwrap_or(0) as f64
    };
    let widths = |per: f64| -> Vec<f64> {
        (0..n)
            .map(|col| (shown.cols[col].chars().count() as f64 * TINY).max(longest(col) * per))
            .collect()
    };
    let gaps = (n - 1) as f64;
    let (mut wide, mut class) = (widths(SMALL), "lf-small lf-mono");
    if wide.iter().sum::<f64>() + gaps * 8.0 > width {
        (wide, class) = (widths(TINY), "lf-tiny lf-mono");
    }
    let gap = if n > 1 {
        ((width - wide.iter().sum::<f64>()) / gaps).clamp(4.0, 14.0)
    } else {
        0.0
    };
    let mut x = left;
    for col in 0..n {
        svg.text((x, top + 9.0), "lf-tiny lf-mono lf-muted", &shown.cols[col]);
        for (r, row) in shown.rows.iter().enumerate() {
            let y = top + 9.0 + pitch * (r + 1) as f64;
            if shown.faded[r] || row[col] == "NULL" {
                svg.text((x, y), &format!("{class} lf-muted"), &row[col]);
            } else {
                svg.text((x, y), class, &row[col]);
            }
        }
        x += wide[col] + gap;
    }
}

/// Draws the edges of a plan whose operator `i` has its box at
/// (`left(i)`, `top(i)`), `high` units high: from each operator up into
/// the one it hands its rows to.
fn draw_edges(
    svg: &mut Svg,
    nodes: &[Node],
    left: impl Fn(usize) -> f64,
    top: impl Fn(usize) -> f64,
    high: f64,
) {
    for (i, node) in nodes.iter().enumerate() {
        let Some(parent) = node.parent else { continue };
        let stub = left(parent) + 7.0;
        let mid = top(i) + high / 2.0;
        svg.line((stub, mid), (left(i), mid), "lf-line");
        let last = !nodes[i + 1..].iter().any(|n| n.parent == Some(parent));
        if last {
            svg.arrow((stub, mid), (stub, top(parent) + high), "lf-line");
        }
    }
}

// A plan as a tree, with the rows on every edge.

/// The queries on offer: the name a parameter or a goal uses, the label
/// of its button, and what it asks for.
const QUERIES: [(&str, &str, &str); 4] = [
    ("fares", "Fares", "the fares by province since 1 December"),
    ("busiest", "Busiest", "the two stations with the most trips"),
    (
        "new",
        "New cards",
        "the trips of the cards issued this year",
    ),
    ("idle", "No trips", "the stations where no trip started"),
];

/// The plan of one of [`QUERIES`], as the query is written.
fn query_plan(which: usize) -> Plan {
    let trips_with_stations = || {
        Box::new(Plan::Join(
            scan("trips"),
            scan("stations"),
            "station_id",
            Kind::Inner,
        ))
    };
    match which {
        // SELECT province, sum(fare_cents) AS fares
        // FROM trips JOIN stations USING (station_id)
        // WHERE started_at >= '2026-12-01' GROUP BY province
        0 => Plan::Aggregate(
            Box::new(Plan::Filter(trips_with_stations(), december())),
            "province",
            vec![Agg::Sum("fare_cents", "fares")],
        ),
        // SELECT name, count(*) AS trips
        // FROM trips JOIN stations USING (station_id)
        // GROUP BY name ORDER BY trips DESC LIMIT 2
        1 => Plan::Limit(
            Box::new(Plan::Sort(
                Box::new(Plan::Aggregate(
                    trips_with_stations(),
                    "name",
                    vec![Agg::Count("trips")],
                )),
                "trips",
            )),
            2,
        ),
        // SELECT trip_id, fare_cents FROM trips WHERE card_id IN
        // (SELECT card_id FROM cards WHERE issued_on >= '2026-01-01')
        2 => Plan::Project(
            Box::new(Plan::Join(
                scan("trips"),
                Box::new(Plan::Project(
                    Box::new(Plan::Filter(
                        scan("cards"),
                        Pred::Cmp("issued_on", Cmp::Ge, Val::Text("2026-01-01")),
                    )),
                    vec!["card_id"],
                )),
                "card_id",
                Kind::Semi,
            )),
            vec!["trip_id", "fare_cents"],
        ),
        // SELECT name FROM stations s WHERE NOT EXISTS
        // (SELECT 1 FROM trips t WHERE t.station_id = s.station_id)
        _ => Plan::Project(
            Box::new(Plan::Join(
                scan("stations"),
                scan("trips"),
                "station_id",
                Kind::Anti,
            )),
            vec!["name"],
        ),
    }
}

/// A query's plan as an indented tree, run on the small tables: the rows
/// every operator hands on, and the output of the one that is chosen.
#[derive(Clone, Debug)]
pub struct Tree {
    /// Which of [`QUERIES`].
    query: usize,
    /// The operator whose output is shown, counted from the root.
    chosen: usize,
    nodes: Vec<Node>,
}

impl Tree {
    /// `query` (a name of [`QUERIES`]) and `node`, counted from the root.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("query", "fares");
        let query = QUERIES.iter().position(|q| q.0 == name).unwrap_or(0);
        let nodes = query_plan(query).run().unwrap_or_default();
        let chosen = usize::try_from(spec.whole("node", 0))
            .unwrap_or(0)
            .min(nodes.len().saturating_sub(1));
        Self {
            query,
            chosen,
            nodes,
        }
    }

    fn node(&self) -> Option<&Node> {
        self.nodes.get(self.chosen)
    }
}

impl Figure for Tree {
    fn size(&self) -> (u32, u32) {
        (400, 324)
    }

    fn draw(&self) -> String {
        const TOP: f64 = 18.0;
        const PITCH: f64 = 25.0;
        const HIGH: f64 = 21.0;
        let mut svg = Svg::new();
        svg.text(
            (8.0, 11.0),
            "lf-small lf-muted",
            "an operator reads the lines indented under it",
        );
        svg.text((386.0, 11.0), "lf-end lf-small lf-muted", "rows out");
        let left = |i: usize| 8.0 + 16.0 * self.nodes[i].depth as f64;
        let top = |i: usize| TOP + PITCH * i as f64;
        draw_edges(&mut svg, &self.nodes, left, top, HIGH);
        for (i, node) in self.nodes.iter().enumerate() {
            let (x, y) = (left(i), top(i));
            let rows = counted(node.out.rows.len(), "row", "rows");
            let label = format!(
                "{} {}, hands on {rows}: show its output",
                node.name, node.detail
            );
            svg.hit(&format!("node:{i}"), &label, |s| {
                s.rect(
                    (x, y, 392.0 - x, HIGH),
                    5.0,
                    if i == self.chosen {
                        "lf-box lf-chosen"
                    } else {
                        "lf-box"
                    },
                );
                s.text((x + 7.0, y + 14.5), "lf-small lf-bold", node.name);
                s.text(
                    (x + 12.0 + BOLD * node.name.chars().count() as f64, y + 14.5),
                    "lf-small lf-mono",
                    &node.detail,
                );
                s.text((386.0, y + 14.5), "lf-end lf-small", &rows);
            });
        }
        let Some(node) = self.node() else {
            return svg.done();
        };
        let under = top(self.nodes.len()) + 9.0;
        svg.text(
            (8.0, under),
            "lf-small lf-bold",
            &format!(
                "{} hands on {} with {}",
                node.name,
                counted(node.out.rows.len(), "row", "rows"),
                counted(node.out.cols.len(), "column", "columns"),
            ),
        );
        draw_rows(
            &mut svg,
            (8.0, under + 5.0),
            384.0,
            12.0,
            &Shown::of(&node.out),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let labels: Vec<&str> = QUERIES.iter().map(|q| q.1).collect();
        vec![pick("query", "Query", &labels, self.query)]
    }

    fn act(&mut self, action: &Action) {
        if let Some(query) = action.picked("query") {
            self.query = query.min(QUERIES.len() - 1);
            self.nodes = query_plan(self.query).run().unwrap_or_default();
            self.chosen = 0;
        }
        if let Some(node) = action.hit("node:").and_then(|n| n.parse::<usize>().ok())
            && node < self.nodes.len()
        {
            self.chosen = node;
        }
    }

    fn readout(&self) -> String {
        let Some(node) = self.node() else {
            return "The plan has no operators.".to_owned();
        };
        let outs: Vec<String> = self
            .nodes
            .iter()
            .map(|n| n.out.rows.len().to_string())
            .collect();
        let takes = if node.key == "scan" {
            format!("reads the table {}", node.detail)
        } else {
            format!("takes {} in", counted(node.rows_in, "row", "rows"))
        };
        let fate = match node.parent {
            Some(parent) => format!("to {}", self.nodes[parent].name),
            None => "as the result".to_owned(),
        };
        format!(
            "The plan for {} has {} operators, which hand on {} rows, read from the top; the chosen {} {takes} and hands {} on {fate}.",
            QUERIES[self.query].2,
            self.nodes.len(),
            listed(&outs),
            node.name,
            counted(node.out.rows.len(), "row", "rows"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let Some(node) = self.node() else {
            return false;
        };
        all_wanted(goal, |key, want| match key {
            "query" => want == QUERIES[self.query].0,
            "node" => want == node.key,
            "at" => is(want, self.chosen),
            "rows" => is(want, node.out.rows.len()),
            "rows_in" => is(want, node.rows_in),
            _ => false,
        })
    }
}

// The clauses of a SELECT in the order they are applied.

/// A clause of the query of the order figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clause {
    Select,
    From,
    Where,
    Group,
    Having,
    OrderBy,
    Limit,
}

impl Clause {
    /// The name a goal or a press uses.
    fn key(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::From => "from",
            Self::Where => "where",
            Self::Group => "group",
            Self::Having => "having",
            Self::OrderBy => "order",
            Self::Limit => "limit",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Select => "SELECT",
            Self::From => "FROM",
            Self::Where => "WHERE",
            Self::Group => "GROUP BY",
            Self::Having => "HAVING",
            Self::OrderBy => "ORDER BY",
            Self::Limit => "LIMIT",
        }
    }

    /// Its lines as written: how far each is indented, in characters, and
    /// its text. `misplaced` puts the test on `count(*)` in WHERE.
    fn lines(self, misplaced: bool) -> Vec<(usize, &'static str)> {
        match self {
            Self::Select => vec![
                (0, "SELECT station_id, count(*) AS trips,"),
                (7, "sum(fare_cents) AS fares"),
            ],
            Self::From => vec![(0, "FROM trips")],
            Self::Where if misplaced => vec![
                (0, "WHERE started_at >= '2026-12-01'"),
                (2, "AND count(*) >= 2"),
            ],
            Self::Where => vec![(0, "WHERE started_at >= '2026-12-01'")],
            Self::Group => vec![(0, "GROUP BY station_id")],
            Self::Having => vec![(0, "HAVING count(*) >= 2")],
            Self::OrderBy => vec![(0, "ORDER BY fares DESC")],
            Self::Limit => vec![(0, "LIMIT 2")],
        }
    }
}

/// The working table after a step, and what the step did.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stage {
    shown: Shown,
    /// What the step did, in a few words.
    says: String,
    /// The binder refuses the query at this step.
    refused: bool,
}

/// A grouped query stepped clause by clause in the order the clauses are
/// applied, with the working table after each step.
#[derive(Clone, Debug)]
pub struct Order {
    /// The step it is on, counted in the order the clauses are applied.
    step: usize,
    /// The test on `count(*)` is written in WHERE, not in HAVING.
    misplaced: bool,
}

impl Order {
    /// `step` (the name of a clause) and `in` ("having" or "where": the
    /// clause that tests `count(*)`).
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            step: 0,
            misplaced: spec.text("in", "having") == "where",
        };
        me.go(spec.text("step", "from"));
        me
    }

    /// The clauses in the order they are written.
    fn written(&self) -> Vec<Clause> {
        let all = [
            Clause::Select,
            Clause::From,
            Clause::Where,
            Clause::Group,
            Clause::Having,
            Clause::OrderBy,
            Clause::Limit,
        ];
        all.into_iter()
            .filter(|c| !(self.misplaced && *c == Clause::Having))
            .collect()
    }

    /// The clauses in the order they are applied.
    fn applied(&self) -> Vec<Clause> {
        let all = [
            Clause::From,
            Clause::Where,
            Clause::Group,
            Clause::Having,
            Clause::Select,
            Clause::OrderBy,
            Clause::Limit,
        ];
        all.into_iter()
            .filter(|c| !(self.misplaced && *c == Clause::Having))
            .collect()
    }

    /// The last step that can be reached.
    fn last(&self) -> usize {
        if self.misplaced {
            1
        } else {
            self.applied().len() - 1
        }
    }

    fn clause(&self) -> Clause {
        self.applied()[self.step.min(self.last())]
    }

    /// Goes to the step of the clause `key` names, or as near as the
    /// query runs.
    fn go(&mut self, key: &str) {
        if let Some(step) = self.applied().iter().position(|c| c.key() == key) {
            self.step = step.min(self.last());
        }
    }

    fn stage(&self) -> Stage {
        let from = stored("trips");
        let test = december();
        let kept = filter(&from, &test).unwrap_or_default();
        let aggs = [
            Agg::Count("count(*)"),
            Agg::Sum("fare_cents", "sum(fare_cents)"),
        ];
        let grouped = aggregate(&kept, "station_id", &aggs).unwrap_or_default();
        let enough = Pred::Cmp("count(*)", Cmp::Ge, Val::Int(2));
        let passed = filter(&grouped, &enough).unwrap_or_default();
        let selected = Table {
            cols: vec!["station_id", "trips", "fares"],
            rows: passed.rows.clone(),
        };
        let sorted = sort_desc(&selected, "fares").unwrap_or_default();
        // The groups as one row each, with the trips that fell into them.
        let groups = || {
            let (station, trip) = (kept.at("station_id"), kept.at("trip_id"));
            let mut shown = Shown::of(&grouped);
            shown.cols.insert(1, "its trips".to_owned());
            for (row, group) in shown.rows.iter_mut().zip(&grouped.rows) {
                let members: Vec<String> = kept
                    .rows
                    .iter()
                    .filter(|r| station.is_some_and(|at| r[at] == group[0]))
                    .filter_map(|r| trip.map(|at| r[at].show()))
                    .collect();
                row.insert(1, members.join(", "));
            }
            shown
        };
        let plain = |shown: Shown, says: String| Stage {
            shown,
            says,
            refused: false,
        };
        match self.clause() {
            Clause::From => plain(
                Shown::of(&from),
                format!(
                    "the table as it is stored: {}",
                    counted(from.rows.len(), "row", "rows")
                ),
            ),
            Clause::Where if self.misplaced => Stage {
                shown: Shown::of(&from),
                says: "refused: count(*) needs groups, and those are made in step 3".to_owned(),
                refused: true,
            },
            Clause::Where => {
                let mut shown = Shown::of(&from);
                for (gone, row) in shown.faded.iter_mut().zip(&from.rows) {
                    *gone = test.truth(&from, row) != Truth::True;
                }
                let dropped = from.rows.len() - kept.rows.len();
                plain(
                    shown,
                    format!(
                        "{} the test and {} dropped, {} go on",
                        counted(dropped, "row fails", "rows fail"),
                        if dropped == 1 { "is" } else { "are" },
                        kept.rows.len()
                    ),
                )
            }
            Clause::Group => plain(
                groups(),
                format!(
                    "the {} rows fall into {} groups; each becomes one row",
                    kept.rows.len(),
                    grouped.rows.len()
                ),
            ),
            Clause::Having => {
                let mut shown = groups();
                for (gone, row) in shown.faded.iter_mut().zip(&grouped.rows) {
                    *gone = enough.truth(&grouped, row) != Truth::True;
                }
                let dropped = grouped.rows.len() - passed.rows.len();
                plain(
                    shown,
                    format!(
                        "{} the test on count(*), {} go on",
                        counted(dropped, "group fails", "groups fail"),
                        passed.rows.len()
                    ),
                )
            }
            Clause::Select => plain(
                Shown::of(&selected),
                "the output columns are computed and get their names".to_owned(),
            ),
            Clause::OrderBy => {
                let named = self
                    .applied()
                    .iter()
                    .position(|c| *c == Clause::Select)
                    .map_or(0, |at| at + 1);
                plain(
                    Shown::of(&sorted),
                    format!(
                        "the {} rows are sorted on fares, a name from step {named}",
                        sorted.rows.len()
                    ),
                )
            }
            Clause::Limit => {
                let mut shown = Shown::of(&sorted);
                for (r, gone) in shown.faded.iter_mut().enumerate() {
                    *gone = r >= 2;
                }
                let stay = shown.left();
                plain(shown, format!("the first {stay} rows are the result"))
            }
        }
    }
}

impl Figure for Order {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        const LINE: f64 = 15.0;
        let mut svg = Svg::new();
        let applied = self.applied();
        let stage = self.stage();
        let mut top = 3.0;
        for clause in self.written() {
            let turn = applied.iter().position(|c| *c == clause).unwrap_or(0);
            let lines = clause.lines(self.misplaced);
            let high = LINE * lines.len() as f64;
            let now = turn == self.step;
            let label = format!(
                "{}, step {} of {}: go to it",
                lines
                    .iter()
                    .map(|line| line.1)
                    .collect::<Vec<_>>()
                    .join(" "),
                turn + 1,
                applied.len()
            );
            svg.hit(&format!("clause:{}", clause.key()), &label, |s| {
                s.rect(
                    (8.0, top + 0.5, 384.0, high - 1.0),
                    4.0,
                    match (now, turn < self.step) {
                        (true, _) => "lf-box lf-chosen",
                        (false, true) => "lf-soft",
                        (false, false) => "lf-clear",
                    },
                );
                let quiet = if turn > self.step { " lf-muted" } else { "" };
                s.text(
                    (19.0, top + 11.0),
                    &format!("lf-mid lf-small lf-bold{quiet}"),
                    &(turn + 1).to_string(),
                );
                for (l, (indent, text)) in lines.iter().enumerate() {
                    s.text(
                        (32.0 + SMALL * *indent as f64, top + 11.0 + LINE * l as f64),
                        &format!("lf-small lf-mono{quiet}"),
                        text,
                    );
                }
                if now {
                    s.text(
                        (386.0, top + 11.0),
                        if stage.refused {
                            "lf-end lf-small lf-bold lf-bad"
                        } else {
                            "lf-end lf-small lf-bold lf-accent"
                        },
                        if stage.refused { "refused" } else { "now" },
                    );
                }
            });
            top += high;
        }
        svg.line((8.0, 127.0), (392.0, 127.0), "lf-rule");
        svg.text(
            (8.0, 141.0),
            "lf-small lf-bold",
            &format!(
                "Step {} of {}: {}",
                self.step + 1,
                applied.len(),
                self.clause().word()
            ),
        );
        svg.text(
            (8.0, 155.0),
            if stage.refused {
                "lf-small lf-bad"
            } else {
                "lf-small"
            },
            &stage.says,
        );
        draw_rows(&mut svg, (8.0, 160.0), 300.0, 12.5, &stage.shown);
        for (r, gone) in stage.shown.faded.iter().enumerate() {
            if *gone {
                svg.text(
                    (386.0, 169.0 + 12.5 * (r + 1) as f64),
                    "lf-end lf-tiny lf-muted",
                    "dropped here",
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "in",
                "The test on count(*) is written in",
                &["HAVING", "WHERE"],
                usize::from(self.misplaced),
            ),
            button("back", "Step back", self.step > 0),
            button("next", "Next step", self.step < self.last()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(place) = action.picked("in") {
            let on = self.clause();
            self.misplaced = place == 1;
            self.step = 0;
            self.go(on.key());
        }
        if let Some(key) = action.hit("clause:") {
            self.go(key);
        }
        match action.pressed() {
            Some("back") => self.step = self.step.saturating_sub(1),
            Some("next") => self.step = (self.step + 1).min(self.last()),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let stage = self.stage();
        let head = format!(
            "Step {} of {}, {}",
            self.step + 1,
            self.applied().len(),
            self.clause().word()
        );
        if stage.refused {
            return format!(
                "{head}: the binder refuses the query before a row is read, because count(*) needs groups and the groups are made in step 3."
            );
        }
        let cols: Vec<String> = stage
            .shown
            .cols
            .iter()
            .filter(|c| *c != "its trips")
            .cloned()
            .collect();
        format!(
            "{head}: {}; the working table now has {} with the columns {}.",
            stage.says,
            counted(stage.shown.left(), "row", "rows"),
            listed(&cols)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let stage = self.stage();
        all_wanted(goal, |key, want| match key {
            "step" => want == self.clause().key(),
            "in" => want == if self.misplaced { "where" } else { "having" },
            "rows" => is(want, stage.shown.left()),
            "refused" => flag(want, stage.refused),
            _ => false,
        })
    }
}

// A predicate over rows with NULLs.

/// The pieces a predicate is put together from: the name a parameter or
/// a goal uses, and the piece.
fn atoms() -> Vec<(&'static str, Pred)> {
    vec![
        ("gt400", Pred::Cmp("fare_cents", Cmp::Gt, Val::Int(400))),
        ("eqnull", Pred::Cmp("fare_cents", Cmp::Eq, Val::Null)),
        ("isnull", Pred::IsNull("fare_cents")),
        ("card10", Pred::Cmp("card_id", Cmp::Eq, Val::Int(10))),
        (
            "in1112",
            Pred::In("card_id", vec![Val::Int(11), Val::Int(12)]),
        ),
        (
            "in11null",
            Pred::In("card_id", vec![Val::Int(11), Val::Null]),
        ),
        ("ne310", Pred::Cmp("fare_cents", Cmp::Ne, Val::Int(310))),
    ]
}

/// How two pieces are joined: the name a parameter or a goal uses.
const JOINS: [&str; 3] = ["alone", "and", "or"];

/// What a predicate comes to for one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Verdict {
    a: Truth,
    b: Truth,
    /// The pieces joined, before any NOT.
    inner: Truth,
    /// The whole predicate.
    whole: Truth,
}

/// A WHERE clause put together from two pieces, a connective and a NOT,
/// judged for every trip in SQL's three values.
#[derive(Clone, Debug)]
pub struct Nulls {
    a: usize,
    b: usize,
    /// Which of [`JOINS`].
    join: usize,
    not: bool,
}

impl Nulls {
    /// `a` and `b` (names of [`atoms`]), `join` (a name of [`JOINS`]) and
    /// `not`.
    pub fn new(spec: &FigureSpec) -> Self {
        let atoms = atoms();
        let find = |name: &str, default: usize| {
            atoms
                .iter()
                .position(|atom| atom.0 == name)
                .unwrap_or(default)
        };
        let join = spec.text("join", "alone");
        Self {
            a: find(spec.text("a", "gt400"), 0),
            b: find(spec.text("b", "isnull"), 2),
            join: JOINS.iter().position(|j| *j == join).unwrap_or(0),
            not: spec.flag("not"),
        }
    }

    /// The rows the predicate is asked about.
    fn table() -> Table {
        project(&stored("trips"), &["trip_id", "card_id", "fare_cents"]).unwrap_or_default()
    }

    fn sql(&self) -> String {
        format!("WHERE {}", self.predicate(self.not).sql())
    }

    /// The predicate, with its NOT when `not`.
    fn predicate(&self, not: bool) -> Pred {
        let atoms = atoms();
        let (a, b) = (atoms[self.a].1.clone(), atoms[self.b].1.clone());
        let inner = match self.join {
            1 => Pred::And(Box::new(a), Box::new(b)),
            2 => Pred::Or(Box::new(a), Box::new(b)),
            _ => a,
        };
        if not {
            Pred::Not(Box::new(inner))
        } else {
            inner
        }
    }

    fn verdicts(&self) -> Vec<Verdict> {
        let atoms = atoms();
        let table = Self::table();
        let (inner, whole) = (self.predicate(false), self.predicate(self.not));
        table
            .rows
            .iter()
            .map(|row| Verdict {
                a: atoms[self.a].1.truth(&table, row),
                b: atoms[self.b].1.truth(&table, row),
                inner: inner.truth(&table, row),
                whole: whole.truth(&table, row),
            })
            .collect()
    }

    /// The rows for which the whole predicate is `truth`.
    fn count(&self, truth: Truth) -> usize {
        self.verdicts().iter().filter(|v| v.whole == truth).count()
    }

    /// The rows the same predicate keeps with its NOT taken away, or put
    /// in front: what its opposite keeps.
    fn opposite(&self) -> usize {
        self.verdicts()
            .iter()
            .filter(|v| v.whole.not() == Truth::True)
            .count()
    }
}

/// A truth value in a box, its word ending on the baseline `y`.
fn draw_truth(svg: &mut Svg, x: f64, y: f64, truth: Truth) {
    let class = match truth {
        Truth::True => "lf-fill-good",
        Truth::False => "lf-box",
        Truth::Unknown => "lf-fill-warn",
    };
    svg.rect((x, y - 9.5, 56.0, 12.5), 3.0, class);
    svg.text((x + 28.0, y), "lf-mid lf-tiny lf-bold", truth.word());
}

impl Figure for Nulls {
    fn size(&self) -> (u32, u32) {
        (400, 230)
    }

    fn draw(&self) -> String {
        const A: f64 = 166.0;
        const B: f64 = 228.0;
        const WHOLE: f64 = 290.0;
        let mut svg = Svg::new();
        let table = Self::table();
        let verdicts = self.verdicts();
        svg.text((8.0, 14.0), "lf-small lf-mono lf-bold", &self.sql());
        for (x, name) in [(8.0, "trip_id"), (54.0, "card_id"), (100.0, "fare_cents")] {
            svg.text((x, 33.0), "lf-tiny lf-mono lf-muted", name);
        }
        svg.text((A + 28.0, 33.0), "lf-mid lf-tiny lf-bold", "A");
        if self.join != 0 {
            svg.text((B + 28.0, 33.0), "lf-mid lf-tiny lf-bold", "B");
        }
        svg.text((WHOLE + 28.0, 33.0), "lf-mid lf-tiny lf-bold", "WHERE");
        svg.text((352.0, 33.0), "lf-tiny lf-muted", "the row");
        for (r, (row, verdict)) in table.rows.iter().zip(&verdicts).enumerate() {
            let y = 48.0 + 15.0 * r as f64;
            let kept = verdict.whole == Truth::True;
            for (x, value) in [8.0, 54.0, 100.0].into_iter().zip(row) {
                let quiet = !kept || *value == Val::Null;
                svg.text(
                    (x, y),
                    if quiet {
                        "lf-small lf-mono lf-muted"
                    } else {
                        "lf-small lf-mono"
                    },
                    &value.show(),
                );
            }
            draw_truth(&mut svg, A, y, verdict.a);
            if self.join != 0 {
                draw_truth(&mut svg, B, y, verdict.b);
            }
            draw_truth(&mut svg, WHOLE, y, verdict.whole);
            svg.text(
                (352.0, y),
                if kept {
                    "lf-tiny lf-bold lf-good"
                } else {
                    "lf-tiny lf-muted"
                },
                if kept { "kept" } else { "dropped" },
            );
        }
        let rows = table.rows.len();
        let kept = self.count(Truth::True);
        svg.text(
            (8.0, 204.0),
            "lf-small",
            &format!(
                "TRUE for {} (kept), FALSE for {}, UNKNOWN for {}",
                counted(kept, "row", "rows"),
                self.count(Truth::False),
                self.count(Truth::Unknown)
            ),
        );
        svg.text(
            (8.0, 220.0),
            "lf-small",
            &format!(
                "{} it keeps {}: the two keep {} of {rows} rows",
                if self.not {
                    "Without the NOT"
                } else {
                    "With NOT in front"
                },
                self.opposite(),
                kept + self.opposite()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let labels: Vec<String> = atoms().iter().map(|atom| atom.1.sql()).collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        vec![
            pick("a", "A", &labels, self.a),
            pick(
                "join",
                "Joined as",
                &["A alone", "A AND B", "A OR B"],
                self.join,
            ),
            pick("b", "B", &labels, self.b),
            toggle("not", "NOT in front", self.not),
        ]
    }

    fn act(&mut self, action: &Action) {
        let most = atoms().len() - 1;
        if let Some(a) = action.picked("a") {
            self.a = a.min(most);
        }
        if let Some(b) = action.picked("b") {
            self.b = b.min(most);
        }
        if let Some(join) = action.picked("join") {
            self.join = join.min(JOINS.len() - 1);
        }
        if action.pressed() == Some("not") {
            self.not = !self.not;
        }
    }

    fn readout(&self) -> String {
        let rows = Self::table().rows.len();
        let kept = self.count(Truth::True);
        format!(
            "{} is TRUE for {kept} of {rows} rows, FALSE for {} and UNKNOWN for {}, so the filter keeps {}; {} it keeps {}, and the two together keep {} of {rows} rows.",
            self.sql(),
            self.count(Truth::False),
            self.count(Truth::Unknown),
            counted(kept, "row", "rows"),
            if self.not {
                "without the NOT"
            } else {
                "with NOT in front"
            },
            self.opposite(),
            kept + self.opposite()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let atoms = atoms();
        let kept = self.count(Truth::True);
        let inner = self
            .verdicts()
            .iter()
            .filter(|v| v.inner == Truth::True)
            .count();
        let lost = Self::table().rows.len() - kept - self.opposite();
        all_wanted(goal, |key, want| match key {
            "a" => want == atoms[self.a].0,
            "b" => want == atoms[self.b].0,
            "join" => want == JOINS[self.join],
            "not" => flag(want, self.not),
            "kept" => is(want, kept),
            "false" => is(want, self.count(Truth::False)),
            "unknown" => is(want, self.count(Truth::Unknown)),
            "unknown_max" => at_most(want, self.count(Truth::Unknown)),
            "inner" => is(want, inner),
            "inner_min" => at_least(want, inner),
            "lost" => is(want, lost),
            "lost_min" => at_least(want, lost),
            _ => false,
        })
    }
}

// A chain of PySpark calls and the plan it builds.

/// A call of the chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Join,
    Where,
    Agg,
    OrderBy,
    Limit,
}

/// The calls in the order they are written.
const CALLS: [Call; 5] = [
    Call::Join,
    Call::Where,
    Call::Agg,
    Call::OrderBy,
    Call::Limit,
];

impl Call {
    fn code(self) -> &'static str {
        match self {
            Self::Join => r#".join(stations, "station_id")"#,
            Self::Where => r#".where("started_at >= '2026-12-01'")"#,
            Self::Agg => r#".groupBy("province").agg(fares)"#,
            Self::OrderBy => r#".orderBy(F.desc("fares"))"#,
            Self::Limit => ".limit(2)",
        }
    }

    /// The method, as a sentence names it.
    fn word(self) -> &'static str {
        match self {
            Self::Join => "join",
            Self::Where => "where",
            Self::Agg => "groupBy",
            Self::OrderBy => "orderBy",
            Self::Limit => "limit",
        }
    }

    /// Its letter in an order such as "jwgol".
    fn letter(self) -> char {
        match self {
            Self::Join => 'j',
            Self::Where => 'w',
            Self::Agg => 'g',
            Self::OrderBy => 'o',
            Self::Limit => 'l',
        }
    }

    /// The plan with this call's operator on top.
    fn onto(self, plan: Plan) -> Plan {
        let plan = Box::new(plan);
        match self {
            Self::Join => Plan::Join(plan, scan("stations"), "station_id", Kind::Inner),
            Self::Where => Plan::Filter(plan, december()),
            Self::Agg => Plan::Aggregate(plan, "province", vec![Agg::Sum("fare_cents", "fares")]),
            Self::OrderBy => Plan::Sort(plan, "fares"),
            Self::Limit => Plan::Limit(plan, 2),
        }
    }
}

/// What a chain of calls comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Built {
    /// The plan of the calls that bind, run.
    nodes: Vec<Node>,
    /// The first call the binder refuses, by its place in the chain, and
    /// why.
    fault: Option<(usize, Unbound)>,
}

impl Built {
    /// What the chain returns, when all of it binds.
    fn result(&self) -> Option<&Table> {
        match self.fault {
            None => self.nodes.first().map(|root| &root.out),
            Some(_) => None,
        }
    }
}

/// Builds the plan of `trips` with the calls `order` on it, one at a
/// time, and runs it.
fn build(order: &[usize]) -> Built {
    let mut plan = Plan::Scan("trips");
    let mut nodes = plan.run().unwrap_or_default();
    for (place, call) in order.iter().enumerate() {
        let next = CALLS[*call % CALLS.len()].onto(plan.clone());
        match next.run() {
            Ok(run) => {
                nodes = run;
                plan = next;
            }
            Err(unbound) => {
                return Built {
                    nodes,
                    fault: Some((place, unbound)),
                };
            }
        }
    }
    Built { nodes, fault: None }
}

/// The written order of the calls.
fn written() -> Vec<usize> {
    (0..CALLS.len()).collect()
}

/// The lines of a chain of PySpark calls, which can be moved, with the
/// plan they build and what it returns beside the written order's.
#[derive(Clone, Debug)]
pub struct Frame {
    /// The calls (places in [`CALLS`]) from the first line to the last.
    order: Vec<usize>,
    /// The call that is chosen, to be moved.
    chosen: usize,
}

impl Frame {
    /// `order` (the letters of the calls, as in "jwgol") and `line` (the
    /// letter of the chosen call).
    pub fn new(spec: &FigureSpec) -> Self {
        let call = |letter: char| CALLS.iter().position(|c| c.letter() == letter);
        let order: Vec<usize> = spec
            .text("order", "jwgol")
            .chars()
            .filter_map(call)
            .collect();
        let mut sorted = order.clone();
        sorted.sort_unstable();
        Self {
            order: if sorted == written() {
                order
            } else {
                written()
            },
            chosen: spec
                .text("line", "w")
                .chars()
                .next()
                .and_then(call)
                .unwrap_or(1),
        }
    }

    /// Where the chosen call is in the chain.
    fn place(&self) -> usize {
        self.order
            .iter()
            .position(|c| *c == self.chosen)
            .unwrap_or(0)
    }

    fn moved(&self) -> bool {
        self.order != written()
    }

    /// Whether the chain returns the rows of the written order, in the
    /// same order.
    fn same(&self) -> bool {
        build(&self.order)
            .result()
            .is_some_and(|table| Some(table) == build(&written()).result())
    }

    fn letters(&self) -> String {
        self.order.iter().map(|c| CALLS[*c].letter()).collect()
    }

    /// What an operator of the small tree is drawn with: shorter than in
    /// the large one.
    fn brief(node: &Node) -> String {
        match node.key {
            "filter" => "from 1 December".to_owned(),
            "aggregate" => "by province".to_owned(),
            _ => node.detail.clone(),
        }
    }

    /// The verdict in a line.
    fn verdict(&self, built: &Built) -> String {
        match &built.fault {
            Some((place, unbound)) => format!(
                "Line {}: {} needs {}, which its input lacks.",
                place + 3,
                CALLS[self.order[*place]].word(),
                unbound.column
            ),
            None if !self.moved() => "The calls as written. Press a line, then move it.".to_owned(),
            None if self.same() => {
                "Another tree, and the same rows as the written order.".to_owned()
            }
            None => "This tree returns other rows than the written order.".to_owned(),
        }
    }
}

impl Figure for Frame {
    fn size(&self) -> (u32, u32) {
        (400, 332)
    }

    fn draw(&self) -> String {
        const TOP: f64 = 151.0;
        const PITCH: f64 = 22.0;
        const HIGH: f64 = 19.0;
        const RIGHT: f64 = 268.0;
        let mut svg = Svg::new();
        let built = build(&self.order);
        let fault_at = built.fault.as_ref().map(|fault| fault.0);
        // The code.
        for (n, y, text) in [
            (1, 13.0, r#"fares = F.sum("fare_cents").alias("fares")"#),
            (2, 29.0, "df = (trips"),
        ] {
            svg.text((18.0, y), "lf-end lf-tiny lf-muted", &n.to_string());
            svg.text((24.0, y), "lf-small lf-mono", text);
        }
        for (place, call) in self.order.iter().enumerate() {
            let y = 45.0 + 16.0 * place as f64;
            let call = CALLS[*call];
            let code = if place + 1 == self.order.len() {
                format!("{})", call.code())
            } else {
                call.code().to_owned()
            };
            let refused = fault_at == Some(place);
            let unreached = fault_at.is_some_and(|at| place > at);
            svg.text(
                (18.0, y),
                "lf-end lf-tiny lf-muted",
                &(place + 3).to_string(),
            );
            let label = format!("Line {}, {code}: choose it", place + 3);
            svg.hit(&format!("line:{}", call.letter()), &label, |s| {
                s.rect(
                    (21.0, y - 11.5, 371.0, 15.0),
                    4.0,
                    if self.order[place] == self.chosen {
                        "lf-clear lf-chosen"
                    } else {
                        "lf-clear"
                    },
                );
                s.text(
                    (24.0 + 4.0 * SMALL, y),
                    match (refused, unreached) {
                        (true, _) => "lf-small lf-mono lf-bold lf-bad",
                        (false, true) => "lf-small lf-mono lf-muted",
                        (false, false) => "lf-small lf-mono",
                    },
                    &code,
                );
                if refused {
                    s.text((386.0, y), "lf-end lf-small lf-bold lf-bad", "refused");
                }
            });
        }
        svg.line((8.0, 130.0), (392.0, 130.0), "lf-rule");
        // The plan: under a refused call, the plan of the calls before it.
        svg.text(
            (8.0, 144.0),
            "lf-small lf-muted",
            "the plan these calls build",
        );
        let shift = usize::from(built.fault.is_some());
        let left = |i: usize| 8.0 + 10.0 * (built.nodes[i].depth + shift) as f64;
        let top = |i: usize| TOP + PITCH * (i + shift) as f64;
        draw_edges(&mut svg, &built.nodes, left, top, HIGH);
        if let Some((place, unbound)) = &built.fault {
            let name = CALLS[self.order[*place]].onto(Plan::Scan("trips")).name();
            svg.rect((8.0, TOP, 250.0, HIGH), 4.0, "lf-fill-bad");
            svg.text(
                (14.0, TOP + 13.5),
                "lf-small lf-bold",
                &format!("{name}: no column {}", unbound.column),
            );
            svg.arrow((15.0, top(0) + HIGH / 2.0), (15.0, TOP + HIGH), "lf-line");
            svg.line(
                (15.0, top(0) + HIGH / 2.0),
                (left(0), top(0) + HIGH / 2.0),
                "lf-line",
            );
        }
        for (i, node) in built.nodes.iter().enumerate() {
            let (x, y) = (left(i), top(i));
            svg.rect((x, y, 258.0 - x, HIGH), 4.0, "lf-box");
            svg.text((x + 6.0, y + 13.5), "lf-small lf-bold", node.name);
            svg.text(
                (x + 11.0 + BOLD * node.name.chars().count() as f64, y + 13.5),
                "lf-small lf-mono",
                &Self::brief(node),
            );
            svg.text(
                (253.0, y + 13.5),
                "lf-end lf-small",
                &counted(node.out.rows.len(), "row", "rows"),
            );
        }
        // What it returns, and what the written order returns.
        svg.text((RIGHT, 144.0), "lf-small lf-muted", "this order returns");
        match built.result() {
            Some(table) if table.rows.is_empty() => {
                svg.text((RIGHT, 171.0), "lf-small lf-bold", "no rows");
            }
            Some(table) => draw_rows(&mut svg, (RIGHT, 149.0), 124.0, 13.0, &Shown::of(table)),
            None => {
                svg.text(
                    (RIGHT, 171.0),
                    "lf-small lf-bold lf-bad",
                    "an error, before",
                );
                svg.text((RIGHT, 184.0), "lf-small lf-bold lf-bad", "any row is read");
            }
        }
        svg.text((RIGHT, 221.0), "lf-small lf-muted", "the written order");
        if let Some(table) = build(&written()).result() {
            draw_rows(&mut svg, (RIGHT, 226.0), 124.0, 13.0, &Shown::of(table));
        }
        let (class, word) = match (built.result().is_some(), self.moved(), self.same()) {
            (false, ..) => ("lf-bold lf-bad", "no result"),
            (true, false, _) => ("lf-bold lf-muted", "as written"),
            (true, true, true) => ("lf-bold lf-good", "the same rows"),
            (true, true, false) => ("lf-bold lf-warn", "other rows"),
        };
        svg.text((RIGHT, 288.0), class, word);
        svg.text((8.0, 322.0), "lf-small", &self.verdict(&built));
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let place = self.place();
        vec![
            button("up", "Move line up", place > 0),
            button("down", "Move line down", place + 1 < self.order.len()),
            button("reset", "Written order", self.moved()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(call) = action
            .hit("line:")
            .and_then(|l| l.chars().next())
            .and_then(|letter| CALLS.iter().position(|c| c.letter() == letter))
        {
            self.chosen = call;
        }
        let place = self.place();
        match action.pressed() {
            Some("up") if place > 0 => self.order.swap(place, place - 1),
            Some("down") if place + 1 < self.order.len() => self.order.swap(place, place + 1),
            Some("reset") => self.order = written(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let built = build(&self.order);
        let calls: Vec<String> = self
            .order
            .iter()
            .map(|c| CALLS[*c].word().to_owned())
            .collect();
        let head = format!("The calls in the order {}", listed(&calls));
        if let Some((place, unbound)) = &built.fault {
            let have: Vec<String> = unbound.have.iter().map(|c| (*c).to_owned()).collect();
            return format!(
                "{head} do not bind: on line {} {} needs the column {}, and its input has only {}, so the query is refused before a row is read.",
                place + 3,
                CALLS[self.order[*place]].word(),
                unbound.column,
                listed(&have)
            );
        }
        let rows: Vec<String> = built
            .result()
            .map(|table| {
                table
                    .rows
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|v| v.show())
                            .collect::<Vec<_>>()
                            .join(" with ")
                    })
                    .collect()
            })
            .unwrap_or_default();
        let returns = if rows.is_empty() {
            "returns no rows".to_owned()
        } else {
            format!(
                "returns {}, {}",
                counted(rows.len(), "row", "rows"),
                listed(&rows)
            )
        };
        let against = match (self.moved(), self.same()) {
            (false, _) => "this is the written order",
            (true, true) => "the same rows as the written order",
            (true, false) => "not the rows of the written order",
        };
        format!(
            "{head} build a plan of {} operators that {returns}: {against}.",
            built.nodes.len()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let built = build(&self.order);
        let rows = built.result().map(|table| table.rows.len());
        all_wanted(goal, |key, want| match key {
            "order" => want == self.letters(),
            "moved" => flag(want, self.moved()),
            "same" => flag(want, self.same()),
            "refused" => flag(want, built.fault.is_some()),
            "rows" => rows.is_some_and(|n| is(want, n)),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn int(n: i64) -> Val {
        Val::Int(n)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("query.plans.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// Every text of the lesson.
    fn words(lesson: &Lesson) -> String {
        let mut all = String::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push_str(body),
                Step::Figure { caption, .. } => all.push_str(caption),
                Step::Question(q) => {
                    all.push_str(&q.prompt);
                    all.push_str(&q.explain);
                    all.push_str(&q.hint);
                }
            }
            all.push('\n');
        }
        all
    }

    /// The rows of a table as text, one string a row.
    fn lines(table: &Table) -> Vec<String> {
        table
            .rows
            .iter()
            .map(|row| row.iter().map(|v| v.show()).collect::<Vec<_>>().join("|"))
            .collect()
    }

    fn result(plan: &Plan) -> Table {
        plan.run().expect("the plan binds")[0].out.clone()
    }

    /// The rows `pred` keeps of the trips.
    fn keeps(pred: &Pred) -> usize {
        filter(&stored("trips"), pred).expect("it binds").rows.len()
    }

    /// One text of a drawing: where it starts and ends, by a cautious
    /// guess at the width of its characters, and its baseline.
    #[derive(Debug)]
    struct Placed {
        from: f64,
        to: f64,
        y: f64,
        text: String,
    }

    fn placed(drawing: &str) -> Vec<Placed> {
        let mut found = Vec::new();
        for part in drawing.split("<text ").skip(1) {
            let attr = |name: &str| -> &str {
                let from =
                    part.find(&format!("{name}=\"")).expect("the attribute") + name.len() + 2;
                &part[from..from + part[from..].find('"').expect("its end")]
            };
            let (x, y): (f64, f64) = (attr("x").parse().unwrap(), attr("y").parse().unwrap());
            let class = attr("class");
            let body = &part[part.find('>').unwrap() + 1..part.find("</text>").unwrap()];
            let text = body
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&amp;", "&");
            let size = if class.contains("lf-tiny") {
                9.5
            } else if class.contains("lf-small") {
                11.0
            } else if class.contains("lf-big") {
                17.0
            } else {
                13.0
            };
            let per = if class.contains("lf-mono") {
                0.6
            } else if class.contains("lf-bold") {
                0.63
            } else {
                0.58
            };
            let wide = text.chars().count() as f64 * size * per;
            let from = if class.contains("lf-mid") {
                x - wide / 2.0
            } else if class.contains("lf-end") {
                x - wide
            } else {
                x
            };
            found.push(Placed {
                from,
                to: from + wide,
                y,
                text,
            });
        }
        found
    }

    /// No text of the drawing leaves it, none is smaller than the figure
    /// says it may be, and no two on one line run into each other.
    fn laid_out(figure: &dyn Figure, state: &str) {
        let drawing = figure.draw();
        let (width, height) = figure.size();
        assert!(width <= 400 && height <= 340, "{state}");
        let texts = placed(&drawing);
        assert!(!texts.is_empty(), "{state}");
        for text in &texts {
            assert!(
                text.from >= 1.0 && text.to <= f64::from(width) - 1.0,
                "{state}: {text:?} leaves the drawing"
            );
            assert!(
                text.y >= 9.0 && text.y <= f64::from(height) - 3.0,
                "{state}: {text:?} is cut off"
            );
            assert!(!text.text.trim().is_empty(), "{state}: an empty text");
        }
        for (i, a) in texts.iter().enumerate() {
            for b in &texts[i + 1..] {
                let apart =
                    (a.y - b.y).abs() >= 9.0 || a.to <= b.from + 0.5 || b.to <= a.from + 0.5;
                assert!(apart, "{state}: {a:?} runs into {b:?}");
            }
        }
        assert!(!drawing.contains("NaN") && !figure.readout().is_empty());
    }

    #[test]
    fn three_values_follow_sqls_tables() {
        use Truth::{False, True, Unknown};
        assert_eq!(Unknown.not(), Unknown);
        assert_eq!((True.not(), False.not()), (False, True));
        assert_eq!((Unknown.and(True), Unknown.and(False)), (Unknown, False));
        assert_eq!((Unknown.or(False), Unknown.or(True)), (Unknown, True));
        assert_eq!(
            (Unknown.and(Unknown), Unknown.or(Unknown)),
            (Unknown, Unknown)
        );
        for a in [True, False, Unknown] {
            for b in [True, False, Unknown] {
                // Both commute, and De Morgan's law holds in three values.
                assert_eq!(a.and(b), b.and(a));
                assert_eq!(a.or(b), b.or(a));
                assert_eq!(a.and(b).not(), a.not().or(b.not()));
            }
        }
        // A comparison with NULL is unknown, on either side.
        assert_eq!(int(5).compare(Val::Null), None);
        assert_eq!(Val::Null.compare(Val::Null), None);
        assert_eq!(int(5).compare(int(7)), Some(Ordering::Less));
        assert_eq!(
            Val::Text("2026-12-01").compare(Val::Text("2026-11-30")),
            Some(Ordering::Greater)
        );
    }

    #[test]
    fn filters_keep_only_true() {
        // Each count is what sqlite3 3.46 returned for the same rows.
        let fare = |cmp, n| Pred::Cmp("fare_cents", cmp, int(n));
        assert_eq!(keeps(&fare(Cmp::Gt, 400)), 5);
        assert_eq!(keeps(&Pred::Not(Box::new(fare(Cmp::Gt, 400)))), 3);
        assert_eq!(keeps(&fare(Cmp::Ne, 310)), 6);
        assert_eq!(keeps(&fare(Cmp::Eq, 310)), 2);
        assert_eq!(keeps(&Pred::Cmp("fare_cents", Cmp::Eq, Val::Null)), 0);
        assert_eq!(keeps(&Pred::IsNull("fare_cents")), 2);
        assert_eq!(
            keeps(&Pred::Or(
                Box::new(fare(Cmp::Gt, 400)),
                Box::new(Pred::IsNull("fare_cents"))
            )),
            7
        );
        let listed = Pred::In("card_id", vec![int(11), Val::Null]);
        assert_eq!(keeps(&listed), 3);
        assert_eq!(keeps(&Pred::Not(Box::new(listed.clone()))), 0);
        assert_eq!(listed.sql(), "card_id IN (11, NULL)");
        assert_eq!(keeps(&Pred::In("card_id", vec![int(11), int(12)])), 5);
        assert_eq!(keeps(&december()), 8);
        assert_eq!(december().sql(), "started_at >= '2026-12-01'");
        // The lesson's numbers.
        let lesson = plans();
        assert_eq!(asked(&lesson, "nullrows"), 6.0);
        let explain = &question(&lesson, "nullrows").explain;
        assert!(explain.contains("returns 2 rows") && explain.contains("8 of 10 rows"));
        // A filter on a column that is not there does not bind.
        let missing = filter(&stored("stations"), &december()).unwrap_err();
        assert_eq!((missing.operator, missing.column), ("Filter", "started_at"));
        assert_eq!(missing.have, ["station_id", "name", "province"]);
    }

    #[test]
    fn the_small_tables_answer_as_sqlite_did() {
        // Fares by province since 1 December.
        assert_eq!(
            lines(&result(&query_plan(0))),
            ["Drenthe|1020", "Groningen|640", "Overijssel|1300"]
        );
        // The two busiest stations.
        assert_eq!(lines(&result(&query_plan(1))), ["Assen|4", "Zwolle|3"]);
        // The trips of the cards issued in 2026.
        assert_eq!(
            lines(&result(&query_plan(2))),
            ["2|310", "5|310", "6|NULL", "7|780", "8|260"]
        );
        // The stations with no trip.
        assert_eq!(lines(&result(&query_plan(3))), ["Beilen"]);
        // Joins by their keys.
        let (trips, stations, cards) = (stored("trips"), stored("stations"), stored("cards"));
        let rows = |l: &Table, r: &Table, key, kind| join(l, r, key, kind).unwrap().rows.len();
        assert_eq!(rows(&trips, &stations, "station_id", Kind::Inner), 10);
        assert_eq!(rows(&trips, &cards, "card_id", Kind::Inner), 8);
        assert_eq!(rows(&trips, &cards, "card_id", Kind::Anti), 2);
        // A left join is the pairs and the rows without a partner.
        let unmatched = rows(&stations, &trips, "station_id", Kind::Anti);
        assert_eq!(
            rows(&stations, &trips, "station_id", Kind::Inner) + unmatched,
            11
        );
        // NOT EXISTS finds card 13; a semi join never multiplies.
        assert_eq!(
            lines(&join(&cards, &trips, "card_id", Kind::Anti).unwrap())[0],
            "13|senior|2025-06-15"
        );
        assert_eq!(rows(&cards, &trips, "card_id", Kind::Semi), 3);
        // An inner join hands the key on once.
        assert_eq!(
            join(&trips, &stations, "station_id", Kind::Inner)
                .unwrap()
                .cols,
            [
                "trip_id",
                "card_id",
                "station_id",
                "started_at",
                "fare_cents",
                "name",
                "province"
            ]
        );
        let lesson = plans();
        assert_eq!(asked(&lesson, "joinrows"), 8.0);
        let explain = &question(&lesson, "joinrows").explain;
        assert!(explain.contains("10 − 2 = 8") && explain.contains("returns 11 rows"));
        // The bag: 10 card ids, 4 distinct with NULL as one of them.
        let ids = project(&trips, &["card_id"]).unwrap();
        assert_eq!(ids.rows.len(), 10);
        assert_eq!(aggregate(&ids, "card_id", &[]).unwrap().rows.len(), 4);
        assert_eq!(trips.rows.len() + stations.rows.len(), 15);
        let text = words(&lesson);
        assert!(text.contains("returns 10 rows") && text.contains("returns 4 rows"));
        assert!(text.contains("all 15 rows") && text.contains("returns 5."));
    }

    #[test]
    fn groups_sums_and_having() {
        let trips = stored("trips");
        let aggs = [Agg::Count("trips"), Agg::Sum("fare_cents", "fares")];
        // GROUP BY station_id over all ten trips.
        let grouped = aggregate(&trips, "station_id", &aggs).unwrap();
        assert_eq!(
            lines(&grouped),
            ["1|3|1820", "2|1|260", "3|4|1070", "4|2|640"]
        );
        // HAVING count(*) >= 3 ORDER BY fares DESC: the question.
        let passed = filter(&grouped, &Pred::Cmp("trips", Cmp::Ge, int(3))).unwrap();
        let sorted = sort_desc(&passed, "fares").unwrap();
        assert_eq!(lines(&sorted), ["1|3|1820", "3|4|1070"]);
        let lesson = plans();
        let last = sorted.rows.last().unwrap()[2];
        assert_eq!(int(asked(&lesson, "having") as i64), last);
        // A sum of nothing but NULLs is NULL, and a count of them is not.
        let unknown = filter(&trips, &Pred::IsNull("fare_cents")).unwrap();
        let summed = aggregate(&unknown, "station_id", &aggs).unwrap();
        assert_eq!(lines(&summed), ["3|1|NULL", "4|1|NULL"]);
        assert_eq!(aggs[1].sql(), "sum(fare_cents) AS fares");
        assert_eq!(Agg::Count("count(*)").sql(), "count(*)");
        // NULL sorts last from high to low, and a limit takes the first.
        let by_fare = sort_desc(&trips, "fare_cents").unwrap();
        assert_eq!(by_fare.rows[0][0], int(7));
        assert_eq!(by_fare.rows[9][4], Val::Null);
        assert_eq!(limit(&by_fare, 3).rows.len(), 3);
    }

    #[test]
    fn the_tree_counts_rows_on_every_edge() {
        let mut f = Tree::new(&fig("plan-tree"));
        // Fares: Aggregate, Filter, Join, Scan trips, Scan stations.
        let outs: Vec<usize> = f.nodes.iter().map(|n| n.out.rows.len()).collect();
        assert_eq!(outs, [3, 8, 10, 10, 5]);
        let names: Vec<&str> = f.nodes.iter().map(|n| n.name).collect();
        assert_eq!(names, ["Aggregate", "Filter", "Join", "Scan", "Scan"]);
        let depths: Vec<usize> = f.nodes.iter().map(|n| n.depth).collect();
        assert_eq!(depths, [0, 1, 2, 3, 3]);
        assert_eq!(f.nodes[2].rows_in, 15);
        // The question: the rows on all five edges.
        let lesson = plans();
        assert_eq!(asked(&lesson, "edges"), outs.iter().sum::<usize>() as f64);
        assert!(
            question(&lesson, "edges")
                .explain
                .starts_with("10 + 5 + 10 + 8 + 3 = 36.")
        );
        // December is 31 days of 365: about 85 million of a billion.
        assert_eq!((1e9_f64 * 31.0 / 365.0 / 1e6).round(), 85.0);
        assert_eq!((365.0_f64 / 31.0).round(), 12.0);
        // It starts on the root.
        assert!(f.reached("query=fares&node=aggregate&rows=3&rows_in=8"));
        let said = f.readout();
        assert!(said.contains("5 operators") && said.contains("3, 8, 10, 10 and 5 rows"));
        assert!(said.contains("takes 8 rows in and hands 3 rows on as the result"));
        let drawn = f.draw();
        assert!(drawn.contains("Aggregate hands on 3 rows with 2 columns"));
        assert!(drawn.contains("by province: sum(fare_cents) AS fares"));
        assert!(drawn.contains("Overijssel") && drawn.contains(">1300<"));
        assert_eq!(drawn.matches("data-hit=\"node:").count(), 5);
        assert_eq!(drawn.matches("lf-chosen").count(), 1);
        // The filter.
        f.act(&hit("node:1"));
        assert!(f.reached("node=filter&rows=8&rows_in=10&at=1"));
        assert!(f.readout().contains("hands 8 rows on to Aggregate"));
        assert!(f.draw().contains("Filter hands on 8 rows with 7 columns"));
        // A scan.
        f.act(&hit("node:4"));
        assert!(
            f.readout()
                .contains("reads the table stations and hands 5 rows on to Join")
        );
        // A press that names no operator changes nothing.
        f.act(&hit("node:9"));
        assert!(f.reached("at=4"));
        // The other queries.
        f.act(&choose("query", 1));
        let outs: Vec<usize> = f.nodes.iter().map(|n| n.out.rows.len()).collect();
        assert_eq!(outs, [2, 4, 4, 10, 10, 5]);
        assert!(f.reached("query=busiest&node=limit"));
        f.act(&choose("query", 2));
        let outs: Vec<usize> = f.nodes.iter().map(|n| n.out.rows.len()).collect();
        assert_eq!(outs, [5, 5, 10, 2, 2, 4]);
        assert_eq!(f.nodes[1].name, "Semi join");
        assert_eq!(f.nodes[1].rows_in, 12);
        f.act(&choose("query", 3));
        let outs: Vec<usize> = f.nodes.iter().map(|n| n.out.rows.len()).collect();
        assert_eq!(outs, [1, 1, 5, 10]);
        assert!(f.draw().contains("Beilen"));
        // Every state is laid out.
        for query in 0..QUERIES.len() {
            f.act(&choose("query", query));
            for node in 0..f.nodes.len() {
                f.act(&hit(&format!("node:{node}")));
                laid_out(&f, &format!("tree {query} {node}"));
            }
        }
        // A parameter that names nothing falls back.
        let f = Tree::new(&fig("plan-tree").set("query", "nope").set("node", 40));
        assert!(f.reached("query=fares&at=4"));
    }

    #[test]
    fn the_join_is_where_beilen_goes() {
        let lesson = plans();
        let (mut f, wanted) = goal(&lesson, "beilen");
        assert!(f.reached("query=busiest&node=limit") && !f.reached(&wanted));
        // Scan stations still has it.
        f.act(&hit("node:5"));
        assert!(f.reached("node=scan&rows=5") && !f.reached(&wanted));
        assert!(f.draw().contains("Beilen"));
        // The join does not.
        f.act(&hit("node:3"));
        assert!(f.reached(&wanted) && f.reached("rows=10"));
        assert!(!f.draw().contains("Beilen"));
        // The join of another query is not the answer.
        f.act(&choose("query", 0));
        f.act(&hit("node:2"));
        assert!(f.reached("node=join") && !f.reached(&wanted));
    }

    #[test]
    fn the_clauses_are_applied_in_their_order() {
        let mut f = Order::new(&fig("plan-order"));
        assert!(f.reached("step=from&rows=10&in=having&refused=0"));
        let mut seen = Vec::new();
        loop {
            laid_out(&f, &format!("order {}", f.step));
            seen.push((f.clause().key(), f.stage().shown.left()));
            if f.step == f.last() {
                break;
            }
            f.act(&press("next"));
        }
        assert_eq!(
            seen,
            [
                ("from", 10),
                ("where", 8),
                ("group", 4),
                ("having", 3),
                ("select", 3),
                ("order", 3),
                ("limit", 2)
            ]
        );
        // The result is the one sqlite3 returned.
        let end = f.stage().shown;
        assert_eq!(end.cols, ["station_id", "trips", "fares"]);
        assert_eq!(end.rows[0], ["1", "2", "1300"]);
        assert_eq!(end.rows[1], ["3", "3", "760"]);
        assert_eq!(end.faded, [false, false, true]);
        assert!(
            f.readout()
                .contains("Step 7 of 7, LIMIT: the first 2 rows are the result")
        );
        // Next does nothing at the end; back goes back.
        f.act(&press("next"));
        assert!(f.reached("step=limit"));
        f.act(&press("back"));
        assert!(f.reached("step=order&rows=3"));
        assert!(f.stage().says.contains("a name from step 5"));
        // A clause can be pressed.
        f.act(&hit("clause:where"));
        assert!(f.reached("step=where&rows=8"));
        let drawn = f.draw();
        assert_eq!(drawn.matches("dropped here").count(), 2);
        assert!(drawn.contains("Step 2 of 7: WHERE"));
        assert!(drawn.contains("2 rows fail the test and are dropped, 8 go on"));
        f.act(&hit("clause:group"));
        let groups = f.stage().shown;
        assert_eq!(
            groups.cols,
            ["station_id", "its trips", "count(*)", "sum(fare_cents)"]
        );
        assert_eq!(groups.rows[2], ["3", "4, 5, 10", "3", "760"]);
        assert_eq!(groups.rows[3], ["4", "6, 9", "2", "640"]);
        assert!(f.readout().contains(
            "the working table now has 4 rows with the columns station_id, count(*) and sum(fare_cents)"
        ));
        // With the test in WHERE the binder stops at step 2.
        f.act(&choose("in", 1));
        assert!(f.reached("in=where&step=where&refused=1"));
        assert!(
            f.readout()
                .contains("Step 2 of 6, WHERE: the binder refuses")
        );
        laid_out(&f, "order refused");
        let drawn = f.draw();
        assert!(drawn.contains("AND count(*) &gt;= 2") && !drawn.contains("HAVING"));
        assert!(drawn.contains(">refused<"));
        f.act(&press("next"));
        f.act(&hit("clause:limit"));
        assert!(f.reached("step=where"));
        f.act(&press("back"));
        assert!(f.reached("step=from&refused=0"));
        laid_out(&f, "order misplaced from");
        // Back in HAVING the step is kept.
        f.act(&choose("in", 0));
        assert!(f.reached("in=having&step=from"));
        // A parameter starts it elsewhere.
        let f = Order::new(&fig("plan-order").set("step", "having"));
        assert!(f.reached("step=having&rows=3"));
    }

    #[test]
    fn having_is_where_meppel_goes() {
        let lesson = plans();
        let (mut f, wanted) = goal(&lesson, "vanish");
        let meppel = |f: &dyn Figure| f.draw().contains(">8<");
        // Trip 8, Meppel's, passes WHERE.
        f.act(&press("next"));
        assert!(f.reached("step=where") && !f.reached(&wanted) && meppel(f.as_ref()));
        f.act(&press("next"));
        assert!(f.reached("step=group&rows=4") && !f.reached(&wanted));
        f.act(&press("next"));
        assert!(f.reached(&wanted) && f.reached("rows=3"));
        assert_eq!(f.draw().matches("dropped here").count(), 1);
        // One step on it is gone, and the goal no longer holds.
        f.act(&press("next"));
        assert!(!f.reached(&wanted) && !meppel(f.as_ref()));
        // Written in WHERE, the query never gets there.
        f.act(&choose("in", 1));
        f.act(&hit("clause:having"));
        assert!(!f.reached(&wanted));
    }

    #[test]
    fn a_predicate_is_judged_row_by_row() {
        let mut f = Nulls::new(&fig("plan-null"));
        // fare_cents > 400.
        assert!(f.reached("a=gt400&join=alone&not=0&kept=5&false=3&unknown=2&lost=2"));
        assert_eq!(f.sql(), "WHERE fare_cents > 400");
        let said = f.readout();
        assert!(said.contains("is TRUE for 5 of 10 rows, FALSE for 3 and UNKNOWN for 2"));
        assert!(said.contains("with NOT in front it keeps 3, and the two together keep 8 of 10"));
        let drawn = f.draw();
        assert_eq!(drawn.matches(">kept<").count(), 5);
        assert_eq!(drawn.matches(">dropped<").count(), 5);
        assert_eq!(drawn.matches(">UNKNOWN<").count(), 4);
        assert!(drawn.contains("TRUE for 5 rows (kept), FALSE for 3, UNKNOWN for 2"));
        // OR IS NULL absorbs the unknowns.
        f.act(&choose("join", 2));
        assert!(f.reached("join=or&b=isnull&kept=7&unknown=0&lost=0"));
        assert_eq!(f.sql(), "WHERE fare_cents > 400 OR fare_cents IS NULL");
        // AND keeps nothing, but does not absorb them: for a NULL fare it
        // is UNKNOWN AND TRUE, which is UNKNOWN.
        f.act(&choose("join", 1));
        assert!(f.reached("kept=0&false=8&unknown=2"));
        // = NULL is unknown for every row, with or without NOT.
        f.act(&choose("join", 0));
        f.act(&choose("a", 1));
        assert!(f.reached("a=eqnull&kept=0&unknown=10&lost=10"));
        f.act(&press("not"));
        assert!(f.reached("not=1&kept=0&unknown=10&inner=0"));
        assert_eq!(f.sql(), "WHERE NOT (fare_cents = NULL)");
        // The longest predicate there is.
        f.act(&choose("a", 5));
        f.act(&choose("b", 5));
        f.act(&choose("join", 1));
        assert_eq!(
            f.sql(),
            "WHERE NOT (card_id IN (11, NULL) AND card_id IN (11, NULL))"
        );
        // Every predicate is laid out, and its counts add up.
        for a in 0..atoms().len() {
            for b in 0..atoms().len() {
                for join in 0..3 {
                    for not in [false, true] {
                        let f = Nulls { a, b, join, not };
                        laid_out(&f, &f.sql());
                        let (t, n, u) = (
                            f.count(Truth::True),
                            f.count(Truth::False),
                            f.count(Truth::Unknown),
                        );
                        assert_eq!(t + n + u, 10);
                        // The opposite keeps what was FALSE, and the
                        // unknown rows are in neither.
                        assert_eq!(f.opposite(), n);
                        assert!(f.reached(&format!("lost={u}")));
                        // What the filter keeps is what the engine keeps.
                        let atoms = atoms();
                        let (pa, pb) = (atoms[a].1.clone(), atoms[b].1.clone());
                        let inner = match join {
                            1 => Pred::And(Box::new(pa), Box::new(pb)),
                            2 => Pred::Or(Box::new(pa), Box::new(pb)),
                            _ => pa,
                        };
                        let whole = if not {
                            Pred::Not(Box::new(inner))
                        } else {
                            inner
                        };
                        assert_eq!(keeps(&whole), t, "{}", f.sql());
                    }
                }
            }
        }
        // The controls say what the pieces are.
        let controls = f.controls();
        let Control::Pick { options, .. } = &controls[0] else {
            panic!("A is a pick");
        };
        assert_eq!(options[5], "card_id IN (11, NULL)");
        assert_eq!(options.len(), 7);
    }

    #[test]
    fn not_in_with_a_null_keeps_nothing() {
        let lesson = plans();
        let (mut f, wanted) = goal(&lesson, "notin");
        // card_id IN (11, 12): NOT of it keeps the three trips of card 10.
        assert!(f.reached("a=in1112&kept=5") && !f.reached(&wanted));
        f.act(&press("not"));
        assert!(f.reached("not=1&kept=3&false=5&unknown=2") && !f.reached(&wanted));
        // With the NULL in the list nothing is kept.
        f.act(&choose("a", 5));
        assert!(f.reached(&wanted) && f.reached("false=3&unknown=7&inner=3"));
        let said = f.readout();
        assert!(said.starts_with("WHERE NOT (card_id IN (11, NULL)) is TRUE for 0 of 10 rows"));
        assert!(said.contains("without the NOT it keeps 3, and the two together keep 3 of 10"));
        // Without the NOT it is not the goal.
        f.act(&press("not"));
        assert!(f.reached("kept=3&false=0&unknown=7") && !f.reached(&wanted));
        // The explanation's other way: = NULL OR card_id = 10, under NOT.
        f.act(&press("not"));
        f.act(&choose("a", 1));
        f.act(&choose("b", 3));
        f.act(&choose("join", 2));
        assert!(f.reached(&wanted) && f.reached("inner=3"));
        // = NULL alone is never TRUE, so it does not count.
        f.act(&choose("join", 0));
        assert!(f.reached("kept=0&inner=0") && !f.reached(&wanted));
        let explain = &question(&lesson, "notin").explain;
        assert!(explain.contains("TRUE for 3 rows, UNKNOWN for 7 and FALSE for none"));
        // The figure of the lesson starts on = NULL.
        let start = lesson
            .steps
            .iter()
            .find_map(|step| match step {
                Step::Figure { figure, .. } if figure.id == "plan-null" => Some(figure.clone()),
                _ => None,
            })
            .expect("the figure is in the lesson");
        assert!(Nulls::new(&start).reached("a=eqnull&kept=0&unknown=10"));
    }

    /// Every order of the five calls.
    fn orders() -> Vec<Vec<usize>> {
        fn extend(so_far: &mut Vec<usize>, all: &mut Vec<Vec<usize>>) {
            if so_far.len() == CALLS.len() {
                all.push(so_far.clone());
                return;
            }
            for call in 0..CALLS.len() {
                if !so_far.contains(&call) {
                    so_far.push(call);
                    extend(so_far, all);
                    so_far.pop();
                }
            }
        }
        let mut all = Vec::new();
        extend(&mut Vec::new(), &mut all);
        all
    }

    #[test]
    fn the_calls_build_the_plan_of_the_query() {
        let f = Frame::new(&fig("plan-frame"));
        let built = build(&f.order);
        assert!(built.fault.is_none());
        let names: Vec<&str> = built.nodes.iter().map(|n| n.name).collect();
        assert_eq!(
            names,
            [
                "Limit",
                "Sort",
                "Aggregate",
                "Filter",
                "Join",
                "Scan",
                "Scan"
            ]
        );
        let outs: Vec<usize> = built.nodes.iter().map(|n| n.out.rows.len()).collect();
        assert_eq!(outs, [2, 3, 3, 8, 10, 10, 5]);
        // What sqlite3 returned for the same query.
        assert_eq!(
            lines(built.result().unwrap()),
            ["Overijssel|1300", "Drenthe|1020"]
        );
        assert!(f.reached("order=jwgol&moved=0&same=1&refused=0&rows=2"));
        let said = f.readout();
        assert!(said.starts_with(
            "The calls in the order join, where, groupBy, orderBy and limit build a plan of 7 operators"
        ));
        assert!(said.contains("returns 2 rows, Overijssel with 1300 and Drenthe with 1020"));
        assert!(said.ends_with("this is the written order."));
        let drawn = f.draw();
        assert!(drawn.contains(".limit(2))") && drawn.contains("df = (trips"));
        assert!(drawn.contains("as written") && drawn.contains("from 1 December"));
        assert_eq!(drawn.matches("data-hit=\"line:").count(), 5);
        // The code of the lesson is the code of the figure.
        let text = words(&plans());
        for call in CALLS {
            assert!(text.contains(call.code()), "{}", call.code());
        }
        assert!(text.contains(r#"fares = F.sum("fare_cents").alias("fares")"#));
    }

    #[test]
    fn only_the_filter_may_pass_the_join() {
        let mut bound = Vec::new();
        let mut same = Vec::new();
        for order in orders() {
            let f = Frame {
                order: order.clone(),
                chosen: 0,
            };
            for chosen in 0..CALLS.len() {
                let f = Frame {
                    order: order.clone(),
                    chosen,
                };
                laid_out(&f, &format!("frame {} {chosen}", f.letters()));
            }
            if f.reached("refused=0") {
                bound.push(f.letters());
            }
            if f.same() {
                same.push(f.letters());
            }
            // A refused chain is not the same as anything.
            assert!(f.reached("refused=0") || !f.same());
        }
        assert_eq!(orders().len(), 120);
        // The join and the filter before the aggregate, the sort after it.
        assert_eq!(bound.len(), 10, "{bound:?}");
        assert_eq!(same, ["jwgol", "wjgol"]);
        let explain = question(&plans(), "reorder").explain.clone();
        assert!(explain.contains("Of the 120 orders the binder refuses 110"));
        assert!(explain.contains("Of the 10 that run, only these two agree"));
        // The limit before the sort: two provinces, not the top two.
        let early = build(&[0, 1, 2, 4, 3]);
        assert_eq!(
            lines(early.result().unwrap()),
            ["Drenthe|1020", "Groningen|640"]
        );
        // The limit first: two trips of November, and nothing after.
        let first = build(&[4, 0, 1, 2, 3]);
        assert!(first.fault.is_none() && first.result().unwrap().rows.is_empty());
        // The filter after the aggregate does not bind.
        let late = build(&[0, 2, 1, 3, 4]);
        let (place, unbound) = late.fault.clone().unwrap();
        assert_eq!((place, unbound.column), (2, "started_at"));
        assert_eq!(unbound.have, ["province", "fares"]);
        assert_eq!(late.nodes[0].name, "Aggregate");
        // The join first needs nothing; the aggregate first needs it.
        assert_eq!(build(&[2, 0, 1, 3, 4]).fault.unwrap().1.column, "province");
        assert_eq!(build(&[3, 0, 1, 2, 4]).fault.unwrap().1.column, "fares");
    }

    #[test]
    fn moving_the_filter_up_keeps_the_rows() {
        let lesson = plans();
        let (mut f, wanted) = goal(&lesson, "reorder");
        assert!(f.reached("order=jwgol&same=1") && !f.reached(&wanted));
        // Up is on, since the filter is chosen; reset is off.
        let enabled = |f: &dyn Figure| -> Vec<bool> {
            f.controls()
                .iter()
                .map(|c| matches!(c, Control::Button { enabled: true, .. }))
                .collect()
        };
        assert_eq!(enabled(f.as_ref()), [true, true, false]);
        // Down first: the filter after the aggregate is refused.
        f.act(&press("down"));
        assert!(f.reached("order=jgwol&refused=1&moved=1&same=0") && !f.reached(&wanted));
        let said = f.readout();
        assert!(said.contains(
            "on line 5 where needs the column started_at, and its input has only province and fares"
        ));
        let drawn = f.draw();
        assert!(drawn.contains("Filter: no column started_at") && drawn.contains(">refused<"));
        assert!(drawn.contains("Line 5: where needs started_at, which its input lacks."));
        assert!(drawn.contains("no result"));
        // Back, and one up: the same rows from another tree.
        f.act(&press("up"));
        f.act(&press("up"));
        assert!(f.reached(&wanted) && f.reached("order=wjgol&rows=2"));
        assert!(f.readout().ends_with("the same rows as the written order."));
        assert!(f.draw().contains("the same rows"));
        let built = build(&[1, 0, 2, 3, 4]);
        let outs: Vec<usize> = built.nodes.iter().map(|n| n.out.rows.len()).collect();
        // The join now takes 8 trips in, where it took 10.
        assert_eq!(outs, [2, 3, 3, 8, 8, 10, 5]);
        assert_eq!(built.nodes[3].rows_in, 13);
        // At the top it cannot go further up.
        assert_eq!(enabled(f.as_ref()), [false, true, true]);
        f.act(&press("up"));
        assert!(f.reached("order=wjgol"));
        // Another line: the limit before the sort gives other rows.
        f.act(&press("reset"));
        f.act(&hit("line:l"));
        f.act(&press("up"));
        assert!(f.reached("order=jwglo&refused=0&same=0&rows=2") && !f.reached(&wanted));
        assert!(f.draw().contains("other rows"));
        assert!(f.readout().ends_with("not the rows of the written order."));
        // And first of all it returns nothing.
        for _ in 0..3 {
            f.act(&press("up"));
        }
        assert!(f.reached("order=ljwgo&rows=0"));
        assert!(f.draw().contains("no rows") && f.readout().contains("returns no rows"));
        // A parameter that is no order of the five calls is the written one.
        let f = Frame::new(&fig("plan-frame").set("order", "jjgol").set("line", "g"));
        assert!(f.reached("order=jwgol") && f.chosen == 2);
    }

    #[test]
    fn the_lesson_is_whole() {
        let lesson = plans();
        assert_eq!(lesson.id, "query.plans");
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions: Vec<_> = lesson.questions().collect();
        assert!((8..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(
            goals >= 2 && numbers >= 3,
            "{goals} goals, {numbers} numbers"
        );
        // Four figures, all with this lesson's prefix, each followed by a
        // question, and never three texts in a row.
        let mut ids = std::collections::BTreeSet::new();
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Figure { figure: spec, .. } => {
                    assert!(spec.id.starts_with("plan-") && figure(spec).is_some());
                    ids.insert(spec.id.clone());
                    assert!(matches!(lesson.steps[at + 1], Step::Question(_)));
                    texts = 0;
                }
                Step::Question(q) => {
                    if let Some(spec) = &q.figure {
                        assert!(spec.id.starts_with("plan-"));
                    }
                    texts = 0;
                }
                Step::Text { .. } | Step::Do { .. } => {
                    texts += 1;
                    assert!(texts <= 2, "three texts in a row at step {at}");
                }
            }
        }
        assert_eq!(ids.len(), 4);
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(
            body.starts_with("**What you can do now**") && body.contains("Next: the optimiser")
        );
        // No em dash, no combining mark, no tab.
        let text = words(&lesson);
        assert!(!text.contains('\u{2014}') && !text.contains('\t'));
        assert!(!text.chars().any(|c| ('\u{0300}'..='\u{036f}').contains(&c)));
        // The rows of the lesson's INSERT are the rows the figures use.
        for (trip, card, station, day, fare) in TRIPS {
            let show = |v: Option<i64>| v.map_or("NULL".to_owned(), |n| n.to_string());
            let row = format!(
                "({trip:>2}, {:>4}, {station}, '{day}', {:>4})",
                show(card),
                show(fare)
            );
            assert!(text.contains(&row), "{row}");
        }
        for (id, name, province) in STATIONS {
            assert!(text.contains(&format!("({id}, '{name}', '{province}')")));
        }
        for (id, kind, day) in CARDS {
            assert!(text.contains(&format!("({id}, '{kind}', '{day}')")));
        }
    }
}
