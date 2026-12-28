#include "stages.h"

Stages stages_start(void) {
    Stages stages = {0};
    stages.now = STAGE_LOAD;
    stages.since = clock();
    return stages;
}

void stage_begin(Stages *stages, Stage stage) {
    const clock_t now = clock();
    stages->of[stages->now].was_at_work = true;
    stages->of[stages->now].took += now - stages->since;
    stages->now = stage;
    stages->since = now;
}

void stages_tell(Stages *stages, Buffer *out) {
    static const char *const names[STAGE_COUNT] = {
        [STAGE_LOAD] = "load",     [STAGE_DECLARE] = "declare", [STAGE_CHECK] = "check",
        [STAGE_ENCODE] = "encode", [STAGE_WRITE] = "write",
    };
    stage_begin(stages, stages->now);
    for (size_t i = 0; i < STAGE_COUNT; ++i) {
        if (stages->of[i].was_at_work) {
            write_string(out, "stage ");
            write_string(out, names[i]);
            write_string(out, ": ");
            decimal(out, (size_t)((double)stages->of[i].took * 1000000 / CLOCKS_PER_SEC));
            write_string(out, " us\n");
        }
    }
}
