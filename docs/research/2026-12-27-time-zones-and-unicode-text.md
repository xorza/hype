# Time zones, and Unicode's rules for text, 2026-12-27

Facts for [time zones](../proposals/time-zones.md) and [Unicode's rules for text](../proposals/unicode-text.md). Nothing here is a decision.

## Time zones

### The table

- **Rules change with little notice.** The [IANA database](https://data.iana.org/time-zones/tzdb/NEWS) had six releases in 2026. The last, 2026f of 27 October, says that Cuba does not set its clocks back on 1 November. British Columbia left the change of clocks on 9 March,
  and the release that says so is of 22 April. 2026f also says that there will be no more leap seconds.
- **Its size**, of 2026f as `zic -b slim` writes it, counted by a script: 598 names, 345 different files, 207 KB in all and 49 KB by zlib. The largest has 2,968 bytes. The text it is made of, `tzdata.zi`, has 105 KB, 25 by zlib.
- **A file says what comes after its last change** by a rule in the form of `TZ`, `EST5EDT,M3.2.0,M11.1.0` ([RFC 9636](https://www.rfc-editor.org/rfc/rfc9636.html)). Each of the 598 has one.
- **Most names, 505, had an offset once that is no whole minute**, that of the sun before there were zones.
- **A day may have no midnight.** 452 names have skipped one at some time, Havana last in March 2026, and by the table again from 2028 on. Toronto went from 23:30 on 30 March 1919 to 00:30, so the 31st began at 00:30, which is neither midnight nor midnight moved on by the hour that was skipped.

### Where each system has it

- **Linux and macOS** have the files, mostly in `/usr/share/zoneinfo`, and `/etc/localtime` is a link into them whose end is the name ([jiff](https://github.com/BurntSushi/jiff/blob/master/PLATFORM.md)). A small container may have neither.
- **Windows has no such files.** Since version 1903 it has [`icu.dll`](https://learn.microsoft.com/en-us/windows/win32/intl/international-components-for-unicode--icu-), whose `ucal_getTimeZoneTransitionDate` gives the next change after a moment. Microsoft's own C++ library [has its `tzdb` from there](https://github.com/microsoft/STL/blob/main/stl/src/tzdb.cpp).
  **It can be years behind.** On a Windows 11 of October 2026 it [held 2022g](https://github.com/kaito2001-osaka/world-clock-widget/issues/49), an hour off for Cairo and Nuuk, where the taskbar was right, and a [second report](https://github.com/tellma-ltd/tellma-platform/issues/180) of December has the same `icu.dll`. A Windows 10 of August 2023 [held 2021a](https://github.com/microsoft/STL/issues/3953), and there the
  library's maintainers say that Windows sets the pace and nothing can be laid over it. These are reports of single machines, not tried here. The offset of Cairo was checked with 2026f.
- **Windows' own zones, in its registry, come [with the monthly update](https://techcommunity.microsoft.com/blog/windows-itpro-blog/how-windows-manages-time-zone-changes/3852632).** They have names of their own: CLDR's [`windowsZones.xml`](https://github.com/unicode-org/cldr/blob/main/common/supplemental/windowsZones.xml) has 142, and one name of IANA's for each is 5.5 KB. `GetDynamicTimeZoneInformation` of `kernel32.dll` says
  [which one is set](https://learn.microsoft.com/en-us/windows/win32/api/timezoneapi/nf-timezoneapi-getdynamictimezoneinformation).
- **On Windows [jiff](https://github.com/BurntSushi/jiff/blob/master/PLATFORM.md) takes the zone that is set from there and a table in the program**, and [Python](https://docs.python.org/3/library/zoneinfo.html#data-sources) advises the package `tzdata`. [Go](https://github.com/golang/go/blob/master/src/time/zoneinfo_windows.go) applies this year's rules of the registry to every year, for the local zone.
- **The table without what no offset needs is 88 KB unpacked**, names and all: 345 zones, 16,770 changes, the largest 1.2 KB. As TZif it is 207 KB, and 49 KB packed.

### What others do

| | Types | A clock time that is skipped, or comes twice | The table |
|---|---|---|---|
| [Temporal](https://github.com/tc39/proposal-temporal/blob/main/docs/zoneddatetime.md), JavaScript | `Instant`, `PlainDate`, `PlainTime`, `PlainDateTime`, `ZonedDateTime` | moved on by what was skipped, and the first; or by an option the earlier, the later, an error | the engine's |
| [Java](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/time/ZonedDateTime.html) | `Instant`, `LocalDate`, `LocalTime`, `LocalDateTime`, `ZonedDateTime` | the same, with methods for the other | the runtime's |
| [jiff](https://github.com/BurntSushi/jiff/blob/master/DESIGN.md), Rust | `Timestamp`, `civil::{Date, Time, DateTime}`, `Zoned` | the same, with options | the system's; in the program on Windows |
| [Go](https://pkg.go.dev/time) | `Time` with a `Location`, for all | one of two, and it "does not guarantee which" | `ZONEINFO`, the system's, Go's own folder, or the package `time/tzdata` |
| [Python](https://peps.python.org/pep-0615/) | `datetime` with or without a zone | by a flag, `fold` | the system's, or the package `tzdata` |

- [iCalendar](https://www.rfc-editor.org/rfc/rfc5545#section-3.3.5) has the first three's rule as well: the first of two, and a skipped one by the offset before the gap.
- **.NET has the local zone in what gives the time**, [`TimeProvider.LocalTimeZone`](https://learn.microsoft.com/en-us/dotnet/api/system.timeprovider), so a test puts both in place at once.
- **Python refused Windows' ICU**, as it gives changes one by one [and not the table](https://peps.python.org/pep-0615/#windows-support-via-microsoft-s-icu-api).
- jiff calls a table in the program "a last resort", as it is as old as the build.
- [RFC 9557](https://www.rfc-editor.org/rfc/rfc9557.html) puts a zone's name behind a date, `2026-12-24T19:30:00+01:00[Europe/Paris]`. The offset and the zone may come to contradict each other as rules change, which it leaves to the program.

## Unicode's rules for text

By version 18.0.0, whose files were counted and packed by a script.

### The standards

- **[UAX #29](https://www.unicode.org/reports/tr29/) has graphemes and words.** Its rules see no dictionary, and it says that words of Thai, Lao, Chinese and Japanese need one. Of a Backspace it says that it may take one character where Delete takes the whole cluster.
- **[UAX #14](https://www.unicode.org/reports/tr14/) has where a line may break and where it must.** Thai, Lao and Khmer need a dictionary there too. By its default rules a space and a mark over it may part, though they are one grapheme.
- **[UAX #15](https://www.unicode.org/reports/tr15/) has the normal forms.** NFKC and NFKD "must not be blindly applied to arbitrary text". Two texts in a form may make one that is not. A text of assigned characters [stays in its form](https://www.unicode.org/policies/stability_policy.html) in all later versions.
- **[UAX #9](https://www.unicode.org/reports/tr9/) has the order of a line with text from right to left**: levels of a whole paragraph, up to 125 deep, then the order within each line once lines are broken.
- Unicode 18 [changed rules of UAX #14 and #29](https://www.unicode.org/versions/Unicode18.0.0/).

### Tried

Graphemes and words by the rules, in a script of 100 lines, and held to the standard's files.

- All 853 cases of graphemes and all 1,944 of words come out right. With the rule for Indic conjuncts as it was before version 18, 10 of graphemes do not.
- **To cut a text at a boundary moves no other boundary**, on either side: none moved at 189,514 cuts between graphemes and 147,910 between words, of the standard's cases and of 60,000 texts made by chance of their characters.

### Tables

As two steps of a table with the block sizes that make it smallest, in KB:

| Graphemes | Words | Lines | Direction | Order of marks | NFD | NFKD |
|---|---|---|---|---|---|---|
| 12.4 | 15.3 | 20.6 | 17.1 | 13.6 | 9.2 and 7.7 of text | 20.7 and 14.6 of text |

The first four in one table take 34.0, where they are 65.4 apart. As numbers in Hype source the four take some 330 KB. With a bit for letters and digits, by which a part is told to be a word, the table of words takes 18.0. Marks are of 55 classes. 961 pairs of characters compose. A character is 4 at the most in NFD and 18 in NFKD, and at most 3 and 11 times the bytes.

The files of cases: 853 for graphemes, 1,944 for words, 19,346 for lines, 20,171 for the forms, 91,707 for direction by characters and 490,846 lines by classes. They are 0.1, 0.3, 3.2, 2.9, 6.9 and 8.0 MB.

### What others do

- **Swift's `Character` is a grapheme** ([SE-0221](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0221-character-properties.md)). Rust has them in a crate, [`unicode-segmentation`](https://docs.rs/unicode-segmentation/latest/unicode_segmentation/trait.UnicodeSegmentation.html): `graphemes`, `unicode_words`, which are the parts with a letter or a digit,
  `split_word_bounds`, which are all, and each with offsets.
- **[ICU4X](https://docs.rs/icu_segmenter/latest/icu_segmenter/) gives places and no parts**, for lines too, and has dictionaries and models for Thai and its like. In [its source](https://github.com/unicode-org/icu4x/tree/main/provider/data/segmenter/data) those are files of 5.2 and 0.9 MB of text, where the rules for graphemes are 47 KB.
- **The crate [`unicode-bidi`](https://docs.rs/unicode-bidi/latest/unicode_bidi/) makes levels of a text, then runs of a line in the order they are seen**, as ICU does, in lists made anew at each call.
- Go has the forms as [a value with methods](https://pkg.go.dev/golang.org/x/text/unicode/norm), `norm.NFC.String(s)`, and Rust [a function for each](https://docs.rs/unicode-normalization/latest/unicode_normalization/).
