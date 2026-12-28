# Time zones

The time as a person reads it, on this machine and elsewhere, with days that are 23 hours long. It is part of `std`. Nothing is built yet, and the shapes below were tried with stubs in today's syntax. The facts are [here](../research/2026-12-27-time-zones-and-unicode-text.md#time-zones).

## Why

A program can say the time in UTC alone, so none can show a person the hour of their own clock. And `Date` means two things, a day and a moment in UTC, so a birthday has an hour, and what is typed into a calendar becomes a moment that nobody meant.

## What it looks like

```
let here = Zones.local(heap)?
let now = Clock.time().in_zone(&here)                     // 2026-12-24T19:30:00+01:00[Europe/Paris]
let clock = now.date_time()
Out.print("${clock.hour():02}:${clock.minute():02}")      // 19:30

let havana = Zones.named(heap, "America/Havana")?
Out.print(now.time().in_zone(&havana))                    // 2026-12-24T14:30:00-04:00[America/Havana]

let same_hour_tomorrow = now.plus_days(1)                 // 23, 24 or 25 hours on
let in_a_day = now.time() + Duration.from_s(86_400)       // 24 hours on

let day = Date.new(2027, 3, 28) else { … }
let start = day.at(2, 30, 0) else { … }                   // a clock time, of no zone yet
let meeting = start.in_zone(&here)                        // 03:30, as Paris skips 02:30 that night
```

## The library

```
Time                                       // as now: a moment. New: it is read from a text, by `Parse`, with a `Z` or an offset
    in_utc() -> DateTime
    in_zone(zone: &Zone) -> Zoned

export struct Date { … }                   // a day: 2026-12-24
    new(year: i64, month: u8, day: u8) -> Option<Date>
    at(hour: u8, minute: u8, second: u8) -> Option<DateTime>
    year()  month()  day()  weekday()
    plus_days(count: i64) -> Date
    plus_months(count: i64) -> Date        // 31 January and a month is the last of February
    days_until(other: Date) -> i64

export struct DateTime { … }               // a day and a clock time, in no zone: 2026-12-24T19:30:00
    date()  hour()  minute()  second()  ns()
    in_utc() -> Time
    in_zone(zone: &Zone) -> Zoned
    meanings_in(zone: &Zone) -> Meanings

export struct Zoned { … }                  // a moment as a zone has it. `Copy`, with a `&Zone` in it
    time()  date_time()  zone()  offset_s() -> i32
    plus_days(count: i64)  plus_months(count: i64)  day_start() -> Zoned

export enum Meanings { Once(only: Zoned), Twice(earlier: Zoned, later: Zoned), Skipped(earlier: Zoned, later: Zoned) }

export struct Zone { … }                   // one offset, which takes no memory, or its changes and the rule after them, which it owns
    utc() -> Zone
    fixed(offset_s: i32) -> Option<Zone>   // less than 24 hours either way
    from_tzif(heap: Heap, name: &Str, bytes: &[u8]) -> Result<Zone, ZoneError>
    name() -> Option<&Str>

export effect Zones {
    export fn local(self: &Self, heap: Heap) -> Result<Zone, ZoneError>
    export fn named(self: &Self, heap: Heap, name: &Str) -> Result<Zone, ZoneError>
}
@non_exhaustive
export enum ZoneError { NotFound, NoTable, Damaged, BadSetting, Io(why: IoError) }
```

| Module of `std` | Holds |
|---|---|
| `date`, `date_time` | `Date` with its `DateError`, which the three texts share, and `DateTime` |
| `zone`, with `zone/tzif` and `zone/rule` | `Zone`, `ZoneError`, and what reads a file and a rule: bytes in, no system |
| `zoned` | `Zoned` and `Meanings` |
| `zones`, with `zones/system` and `zones/table` | the effect, what asks the system, and `TableZones`, which finds a zone in `assets/zones.bin` |
| `platform/zone_key`, for Windows alone | which zone is set, by `GetDynamicTimeZoneInformation` |

## Decided

**The types**

- **A moment, a day, a clock time and a moment in a zone are four types**, as Temporal, Java and jiff have them, so what has no zone is never taken for a moment. Refused: one type for all, as Go's `Time`; `Date` as it is now, which is always in UTC and does not say so in its name.
- **A clock time becomes a moment only by naming a zone, or UTC.** `in_utc` stands beside `in_zone` as it needs no `Zone` and always has one answer: headers of HTTP, certificates and logs go by it.
- **`Date`, `DateTime` and `Time` are each `Eq`, `Ord`, `Hash`, `Show` and `Parse`, and read back what they write.** So a request's path and a command line take each of them by the trait they go by now. A `Zoned` has a `Show` alone: whether two are one, the moment or the zone too, is said by comparing `time()`.
- **Every `Time` has a `DateTime` in every zone, and at the two ends of time not every `DateTime` a `Time`.** `Date.new` and `at` give `None` for a day that no `Time` is of, as now, and what is counted past the end is a panic, as `+` of a `Duration` is.
- **No type for a time of day alone**, as Java's `LocalTime`, until a program needs one: `day.at(9, 0, 0)` makes the moment from three numbers.
- **`Zoned` keeps a `&Zone`**, as [a value has one owner](../DESIGN.md#destructors) here, so a program loads its zones once and lends them. It is `Copy`, which jiff's, that counts its holders, is not. Refused: a type parameter for the zone, as chrono has it, which each function that takes a date then has too. Cost: who
  stores one stores its zone beside it, or better the `Time`.
- **The person's own days are counted in days, and hours in `Duration`.** `plus_days` and `plus_months` keep the clock time, and `+` is for a moment alone. Refused: `+` with a day of 24 hours on a `Zoned`; one type for years down to nanoseconds, as jiff's `Span`, with rules for rounding, until a program needs it.

**Skipped and repeated times**

- **`in_zone` moves a skipped time on by what was skipped, and takes the first of two**, as iCalendar, Temporal, Java and jiff do. Refused: an error, for something that happens twice a year and that no test meets; what Go does, one of the two and no word which.
- **`meanings_in` gives every answer**, for a calendar that asks the person, and `in_zone` is it with the choice made. Of `Skipped`, `later` goes by the offset before the gap and `earlier` by the one after it. Refused: an option on `in_zone`, by which one that rejects would turn its result into a `Result`.
- **`day_start` is the first moment of the day**, as midnight itself is skipped in some zones, in Havana last in March 2026.

**Where zones come from**

- **The rules come from the system where it has the table, on Linux and macOS**, as that is renewed while a program is not: 2026 had six releases, one five days before the change it told of. Refused: a table in each program, which is wrong after the next law, and says nothing.
  - **Linux and macOS**: the files of `/usr/share/zoneinfo`. The local one is `TZ` where that is set, by a name or a rule, then `/etc/localtime`, whose link gives the name. With neither it is UTC, as [the system has it](https://www.freedesktop.org/software/systemd/man/latest/localtime.html). A path in `TZ` is read as a file, as C libraries do, for `TZ=:/etc/localtime` is common. An empty one is UTC, and nonsense is `BadSetting`, where they take UTC without a word. A system with no such folder is `NoTable`.
  - **Windows**: the table of `std`, as Windows has none with IANA's names that is kept up. The system says which zone is set, by a name of its own, and [CLDR's list](https://github.com/unicode-org/cldr/blob/main/common/supplemental/windowsZones.xml), 5.5 KB beside the table, gives IANA's. One that is not in the list is `NotFound`. `TZ` is not read there, as nothing of Windows sets it in this form. As jiff does, but for `TZ`.
    Refused: `icu.dll`, as Microsoft's C++ library has it, which [has been found years behind](../research/2026-12-27-time-zones-and-unicode-text.md#where-each-system-has-it) and does not say so; Windows' own zones, as .NET has them, 142 in all, whose past is not whole and whose names need the same list. Cost: a program is as new as the Hype it was built with, and 93 KB larger where it asks for a zone.
- **An effect of its own, `Zones`**, so a signature says who asks where the person is, and a test puts a zone in place. Refused: the local zone in `Clock`, as .NET has it, by which each clock made for a test needs a zone too, and what only measures time could ask for the place; `Fs`, as Windows has no file for it.
- **Nothing is kept between calls.** A program holds the `Zone` it loaded, and asks for the local one again when it wants to know of a change, as where the person travels.
- **`std` holds the table in its `assets/`, by [`embed_bytes`](embed.md)**, and it is in no program that does not reach it. It has 88 KB, in a layout of its own without what no offset needs. Refused: TZif files, 207 KB, or 49 KB packed, which `std` cannot unpack, as `hype.compress` stands above it.
- **`TableZones` takes its rules on every system**, `with Zones = TableZones() { … }`, for containers with nothing but the program and for tests that are to give the same everywhere. Which zone is set it asks as the default does. Refused: a package `hype.zone_table`, a second copy of what `std` has; the table taken unasked where the files are missing, which makes every program on Linux 88 KB larger.
- **A file is not trusted.** One of more than 64 KiB, with changes out of order, an offset outside of what [RFC 9636](https://www.rfc-editor.org/rfc/rfc9636.html#section-3.2) allows, or leap seconds, which no `Time` counts, is `Damaged`. A name has letters, digits, `_`, `+`, `-` and single `/` between them, so none leads out of the folder, and any other is `NotFound`.
- **A name is taken as the table writes it, `Europe/Paris`.** macOS would open `europe/paris` too, so the name of what was opened is compared. Refused: any case, by which each name is looked for in a list of 598.

**Texts**

- **A `Zoned` is written by [RFC 9557](https://www.rfc-editor.org/rfc/rfc9557.html)**, `2026-12-24T19:30:00+01:00[Europe/Paris]`, and with the offset alone where the zone has no name. An offset of old that is no whole minute has its seconds, `+00:09:21`, as Java writes it, so the text is still the same moment.
- **`Time` reads an offset and always writes `Z`**, as `2026-12-24T19:30:00+01:00` is one moment, and most programs send it so.
- **No `Zoned` is read from a text.** Its offset and its zone may contradict each other after a law, and something has to give. What is to happen at a clock time is kept as a `DateTime` and the name of a zone, and what has happened as a `Time`. The documentation says so first.
- **No language of patterns**, as `%Y-%m-%d`: `"${d.day()}.${d.month():02}."` is checked as the program is compiled. Names of months, and which order a country has, wait for a package of languages.

**What keeps dates**

- **`hype.serial` writes `Time`, `Date` and `DateTime` as their texts in every format**, in [`.hon`](../HON.md) too, `at: "2026-12-24T18:30:00Z"`, as Temporal and jiff do in JSON. It has none of them today, so a program with a date in its settings writes its own. Refused: numbers in `packed`, smaller, by which one type has two shapes. A `Zoned` has none, by the rule above.
- **`hype.sqlite` takes `Date` and `DateTime` as values beside [`Time`](sqlite.md)**, each by its text, a `DateTime` with nine digits after the second, so they sort as they are and SQLite's own functions read them. It is built after batch 1 and has them from the start.

**Left out until a program needs one**: a list of all names, the week's number in the year, the difference of two dates in months, short names as `CET`, which are not one-to-one and which Windows has others of, and whether it is summer time, which Ireland has the other way round.

## What is not known

- **What Windows says of a person who has switched summer time off.** Batch 4 looks at `DynamicDaylightTimeDisabled` and at the dates beside it. If they tell it for certain, `local` is the standard offset alone, as the taskbar shows it.

## The plan

Batch 1 is built early, as it gives `Date` another meaning and [what breaks programs comes early](../roadmap.md). The others break nothing and come later.

1. **`Date`, `DateTime`, and a `Time` that reads an offset**, and every caller: `log`, `http`, `tls`, `archive` and the case `run/clock`. `hype.serial` gets the three in the same batch. Tests: each text there and back, in JSON too; the days of 800 years as now; months from the 31st and over a leap day, either way; offsets from `-23:59` to `+23:59`; the first and last `Time`.
2. **`Zone` from TZif and from a rule, `Zoned` and `Meanings`**, which ask no system. Tests, with files written in the test: each reason to be `Damaged`; a gap, an overlap, a change of a quarter of an hour, a day with no midnight, Toronto in 1919, summer time that is below zero, the years after the last change, a moment before the first, and files cut short at each byte.
3. **`Zones` on Linux and macOS.** `library/std/tests/zones.py`, a line of CI's action `library` by [the rule for such scripts](../../library/AGENTS.md#its-tests-and-scripts), compares each name with Python's `zoneinfo`: a second before, at and after each change, up to 2100. Tests: `TZ` in each form, a name with `..`, a link, a file with no name, nothing at all.
4. **The table and `TableZones`, and with them `Zones` on Windows**, after [embedded files](embed.md). `library/scripts/zones.py` writes `zones.bin` from IANA's release and CLDR's list, and a job of CI says when either has a newer one, as `upstream.py` does for what is translated. Tests: every zone of the table against the system's by the script of batch 3; a name of Windows' that is in the list, and one that is not; a table cut short.
5. **The rules go to `library/std/AGENTS.md`**, in the place of "A `Date` is in UTC", `Zones` into the list of effects of [`DESIGN.md`](../DESIGN.md#side-effects), and this file is deleted.
