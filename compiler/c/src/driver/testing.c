#include "testing.h"
#include "benches.h"
#include "calls/runtime.h"
#include "cases.h"
#include "sema/mir/mir.h"
#include <errno.h>
#include <stdlib.h>
#include <string.h>

bool passed(const Child *child) {
    return !child->problem && !child->end.killed && !child->end.code;
}

static void show_tail(Buffer *out, const Capture *capture) {
    if (capture->dropped) {
        write_string(out, "    ... ");
        decimal(out, capture->dropped);
        write_string(out, " bytes before\n");
    }
    const Text text = captured(out->arena, capture);
    for (size_t start = 0; start < text.length;) {
        size_t end = start;
        while (end < text.length && text.data[end] != '\n') {
            ++end;
        }
        size_t length = end - start;
        if (end < text.length && length && text.data[end - 1] == '\r') {
            --length;
        }
        write_string(out, "    ");
        append_readable(out, (Text){text.data + start, length});
        write_string(out, "\n");
        start = end + 1;
    }
}

void show_failure(Buffer *out, const Child *child) {
    if (child->problem) {
        write_string(out, "    not run: ");
        io_reason(out, child->problem);
        write_string(out, "\n");
        return;
    }
    show_tail(out, &child->output);
    show_tail(out, &child->error);
    if (child->end.killed || (child->end.code != 101 && child->end.code != 1)) {
        write_string(out, "    ended by ");
        write_end(out, child->end);
        write_string(out, "\n");
    }
}

typedef struct {
    Child result;
    enum { WAITING, FAILED_CASE, FINISHED } state;
    CaseFailure failure;
} TestResult;

typedef struct {
    const Listed *list;
    TestResult *results;
    const TestOptions *options;
    size_t count, printed, failed;
    Buffer out;
} Report;

static bool print_ready(Report *report) {
    Buffer *out = &report->out;
    out->length = 0;
    while (report->printed < report->count && report->results[report->printed].state == FINISHED) {
        const size_t index = report->printed++;
        const Listed *listed = &report->list[index];
        const TestResult *result = &report->results[index];
        const Child *child = &result->result;
        write_string(out, "test ");
        write_string(out, listed->shown);
        if (passed(child)) {
            write_string(out, " ... ok\n");
            continue;
        }
        ++report->failed;
        write_string(out, " ... failed");
        if (result->failure.number) {
            write_string(out, " at case ");
            decimal(out, result->failure.number);
            write_string(out, " of ");
            decimal(out, (uint64_t)listed->test->count * report->options->times);
        }
        if (!child->problem && report->options->seed) {
            write_string(out, " with --seed ");
            decimal(out, *report->options->seed);
        }
        write_string(out, "\n");
        show_failure(out, child);
        if (result->failure.note) {
            write_string(out, "    ");
            write_string(out, result->failure.note);
            if (result->failure.problem) {
                io_reason(out, result->failure.problem);
            }
            write_string(out, "\n");
        }
    }
    return !out->length || host_write(host_stream(1), (Text){out->data, out->length});
}

static void slow(Arena *arena, const Listed *listed) {
    const ArenaMark mark = arena_mark(arena);
    const char *line = combine(arena, "test ", listed->shown, " has run for 60 s\n");
    (void)host_write(host_stream(2), (Text){line, strlen(line)});
    arena_rewind(arena, mark);
}

typedef struct {
    Arena memory;
    size_t index;
    uint64_t slow_ns;
} Slot;

static bool launch_tests(Report *report) {
    Arena *arena = report->out.arena;
    size_t width = host_parallelism();
    if (report->options->jobs && width > report->options->jobs) {
        width = report->options->jobs;
    }
    if (width > report->count) {
        width = report->count;
    }
    Child *jobs = NEW(arena, Child, width);
    Slot *slots = NEW(arena, Slot, width);
    for (size_t i = 0; i < width; ++i) {
        slots[i] = (Slot){.memory = {.exhausted = arena->exhausted}, .index = SIZE_MAX};
        jobs[i] = (Child){0};
    }
    bool ok = true;
    size_t next = 0, ended = 0;
    while (ended < report->count) {
        uint64_t until_ns = UINT64_MAX;
        const uint64_t now = monotonic_ns();
        for (size_t i = 0; i < width; ++i) {
            Child *child = &jobs[i];
            Slot *slot = &slots[i];
            if (child->active && slot->slow_ns <= now) {
                slow(arena, &report->list[slot->index]);
                slot->slow_ns = UINT64_MAX;
            }
            while (!child->active) {
                if (slot->index != SIZE_MAX) {
                    TestResult *result = &report->results[slot->index];
                    const Test *test = report->list[slot->index].test;
                    if (passed(child)) {
                        *result = (TestResult){.state = FINISHED};
                    } else {
                        result->result = *child;
                        result->state = !child->problem && test->count ? FAILED_CASE : FINISHED;
                        arena_adopt(arena, &slot->memory);
                    }
                    arena_clear(&slot->memory);
                    slot->index = SIZE_MAX;
                    ++ended;
                }
                if (next == report->count) {
                    break;
                }
                slot->index = next++;
                const Cases cases = cases_of(&report->list[slot->index], report->options);
                slot->slow_ns = monotonic_ns() + UINT64_C(60000000000);
                start_test(&slot->memory, child, &cases);
            }
            if (child->active && slot->slow_ns < until_ns) {
                until_ns = slot->slow_ns;
            }
        }
        if (!print_ready(report)) {
            ok = false;
            break;
        }
        if (ended < report->count) {
            host_events(arena, jobs, width, until_ns);
        }
    }
    for (size_t i = 0; i < width; ++i) {
        if (jobs[i].active) {
            host_stop(&jobs[i]);
        }
        arena_clear(&slots[i].memory);
    }
    return ok;
}

static int run_selected(Arena *arena, const TestOptions *options, const Listed *list, size_t count,
                        size_t left_out) {
    TestResult *results = NEW(arena, TestResult, count);
    memset(results, 0, count * sizeof *results);
    Report report = {.list = list,
                     .results = results,
                     .options = options,
                     .count = count,
                     .out = {.arena = arena}};
    if (!launch_tests(&report)) {
        return EXIT_FAILURE;
    }
    uint64_t left_ns = UINT64_C(10000000000);
    while (report.printed < count) {
        const Cases cases = cases_of(&list[report.printed], options);
        TestResult *result = &results[report.printed];
        result->failure = find_case(arena, &cases, &result->result, &left_ns);
        result->state = FINISHED;
        if (!print_ready(&report)) {
            return EXIT_FAILURE;
        }
    }
    Buffer *out = &report.out;
    out->length = 0;
    if (count) {
        write_string(out, "\n");
    }
    if (report.failed) {
        decimal(out, report.failed);
        write_string(out, " of ");
    }
    decimal(out, count);
    write_string(out, count == 1 ? " test" : " tests");
    write_string(out, report.failed ? " failed" : " passed");
    if (left_out) {
        write_string(out, ", ");
        decimal(out, left_out);
        write_string(out, " not run");
    }
    write_string(out, "\n");
    return host_write(host_stream(1), (Text){out->data, out->length}) && !report.failed
               ? EXIT_SUCCESS
               : EXIT_FAILURE;
}

int run_tests(Checked *checked, Request *requests, const Command *command) {
    Program *program = checked->program;
    Buffer *errors = &program->diagnostics;
    Arena *arena = program->arena;
    const bool tests = command->kind == COMMAND_TEST;
    const char *only = tests ? command->options.tests.only : command->options.benches.only;
    size_t total = 0;
    for (const Request *r = requests; r; r = r->next) {
        const Package *package = r->package;
        if (package->test_count && !package->test_entry) {
            write_string(errors,
                         "error: `hype.core` has nothing that says which of its tests to run: "
                         "they run with those of a workspace that has `hype.std` too\n");
            return EXIT_FAILURE;
        }
        total += package->test_count;
    }
    Listed *list = NEW(arena, Listed, total);
    size_t count = 0;
    for (const Request *r = requests; r; r = r->next) {
        const Package *package = r->package;
        const size_t first = count;
        for (size_t i = 0; i < package->test_count; ++i) {
            const Test *test = &package->tests[i];
            const char *name = requests->next
                                   ? combine(arena, package->manifest.name, "/", test->name)
                                   : test->name;
            if (!only || strstr(name, only)) {
                list[count++] = (Listed){.test = test, .shown = name, .package = package};
            }
        }
        if (count == first) {
            continue;
        }
        const char *path = destination(program, package);
        if (!path) {
            return EXIT_FAILURE;
        }
        const char *executable = absolute_path(arena, path);
        if (!executable) {
            const int saved = errno;
            write_path(errors, path);
            write_string(errors, ": error: ");
            io_reason(errors, saved);
            write_string(errors, "\n");
            return EXIT_FAILURE;
        }
        for (size_t i = first; i < count; ++i) {
            list[i].executable = executable;
        }
    }
    if (only && !count) {
        write_string(errors,
                     tests ? "error: no test's name holds `" : "error: no bench's name holds `");
        write_string(errors, only);
        write_string(errors, "`\n");
        return EXIT_FAILURE;
    }
    OlderBuild *older = NULL;
    if (!tests && command->options.benches.against) {
        older =
            read_older(program, &command->options.benches, list, count, requests && requests->next);
        if (!older) {
            return EXIT_FAILURE;
        }
    }
    lower_runs(checked);
    for (size_t i = 0; i < count; ++i) {
        const Package *package = list[i].package;
        if (i && package == list[i - 1].package) {
            continue;
        }
        checked->entry = package->test_entry;
        if (!write_program(checked, destination(program, package))) {
            return EXIT_FAILURE;
        }
    }
    if (tests) {
        return run_selected(arena, &command->options.tests, list, count, total - count);
    }
    return run_benches(program, older, list, count);
}
