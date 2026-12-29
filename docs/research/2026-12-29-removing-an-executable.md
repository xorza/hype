# Windows and an executable that just ran

A program writes an executable of 38 KB, each with bytes of its own but in one of the runs, runs it to its end, and takes its folder away at once by Rust's `fs::remove_dir_all`, on 16 or 48 threads. On a desktop of 16 threads with Windows 11, on 2026-12-29.

| Executables | Refused | Error |
| --- | --- | --- |
| 45,619 | 7 | 5, `ERROR_ACCESS_DENIED` |

- Four of the seven were asked who had the file, by `NtQueryInformationFile` and `FileProcessIdsUsingFileInformation`: no process. So it is neither the program nor one that looks for viruses, but the system, which still has the file [mapped](https://learn.microsoft.com/windows-hardware/drivers/ddi/ntddk/ns-ntddk-_file_disposition_information_ex).
- Each was gone between 1.3 and 4.4 ms after the first refusal, on the second try where that was counted.
- Of 8,361 that were taken away with tries for up to 2 s, none failed.
