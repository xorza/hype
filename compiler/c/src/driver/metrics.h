#pragma once
#include "base/arena.h"
#include "driver/host.h"
#include "sema/program/checked.h"
#include "source/text.h"

// What `--metrics` tells of a command, by the names that the compiler in Hype has for it. That one
// has more stages: `optimize`, which this one does not, and `link`, which here is part of
// `STAGE_ENCODE`.
typedef enum {
    // The files are read and parsed.
    STAGE_LOAD,
    // What they declare is read.
    STAGE_DECLARE,
    // The bodies are checked and lowered.
    STAGE_CHECK,
    STAGE_ENCODE,
    STAGE_WRITE,
    STAGE_COUNT
} Stage;
typedef struct {
    HostTimes times;
    size_t blocks, bytes;
} Reading;
typedef struct {
    const Memory *memory;
    FileCounts files;
    Stage now;
    Reading since;
    struct {
        bool was_at_work;
        Reading took;
        size_t held_max;
    } of[STAGE_COUNT];
    // Of all programs that were checked together.
    struct {
        // An instance is a function that runs, a generic one once for each of its arguments.
        size_t packages, proven, files, lines, instances;
    } programs;
} Metrics;
// Of a command that begins to load.
Metrics metrics_start(const Memory *memory);
// Begins a stage, by which the one before it ends.
void stage_begin(Metrics *metrics, Stage stage);
void metrics_checked(Metrics *metrics, const Checked *checked);
// Appends a line for each stage that was at work, and one each for the programs, the files and the
// process.
void metrics_tell(Metrics *metrics, Buffer *out);
