#pragma once
#include "source/text.h"
#include <time.h>

// What `--stages` tells of a command, by the names that the compiler in Hype has for them. That one
// has more: `optimize`, which this one does not, and `link`, which here is part of `STAGE_ENCODE`.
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
// Processor time, the only clock of C99 that measures less than a second, which on Windows is the
// time that passes. It is that of the one thread there is.
typedef struct {
    Stage now;
    clock_t since;
    struct {
        bool was_at_work;
        clock_t took;
    } of[STAGE_COUNT];
} Stages;
// Of a command that begins to load.
Stages stages_start(void);
// Begins a stage, by which the one before it ends.
void stage_begin(Stages *stages, Stage stage);
// Appends a line for each that was at work, in whole microseconds.
void stages_tell(Stages *stages, Buffer *out);
