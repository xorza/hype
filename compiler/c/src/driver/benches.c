#include "benches.h"
#include "bench_report.h"
#include "calls/runtime.h"
#include <errno.h>
#include <float.h>
#include <stdlib.h>
#include <string.h>

typedef struct OldBench OldBench;
struct OldBench {
    const char *name, *shown;
    OldBench *next;
    bool present;
};
struct OlderBuild {
    const char *executable;
    OldBench *names;
};

static bool next_line(Text *rest, Text *line) {
    const char *mark = memchr(rest->data, 0, rest->length);
    if (!mark) {
        return false;
    }
    const char *start = mark + 1, *end = rest->data + rest->length;
    const char *newline = memchr(start, '\n', (size_t)(end - start));
    if (!newline) {
        return false;
    }
    *line = (Text){start, (size_t)(newline - start)};
    *rest = (Text){newline + 1, (size_t)(end - (newline + 1))};
    return true;
}

static OlderBuild *older_error(Program *program, const char *path, const char *reason, int error) {
    Buffer *out = &program->diagnostics;
    write_path(out, path);
    write_string(out, ": error: ");
    if (reason) {
        write_string(out, reason);
    } else {
        io_reason(out, error);
    }
    write_string(out, "\n");
    return NULL;
}

OlderBuild *read_older(Program *program, const BenchOptions *options, const Listed *list,
                       size_t count, bool qualified) {
    Arena *arena = program->arena;
    if (count && list[0].package != list[count - 1].package) {
        Buffer *out = &program->diagnostics;
        write_string(
            out,
            "error: `--against` takes an older build of one package, and several have benches: ");
        for (size_t i = 0; i < count; ++i) {
            if (!i || list[i].package != list[i - 1].package) {
                write_string(out, i ? ", `" : "`");
                const char *folder = list[i].package->folder;
                write_path(out, *folder ? folder : ".");
                write_string(out, "`");
            }
        }
        write_string(out, "\n");
        return NULL;
    }
    const char *path = host_path(arena, options->against);
    const char *real = canonical(arena, path);
    if (!real) {
        return older_error(program, path, NULL, errno);
    }
    if (count) {
        const char *written = canonical(arena, list[0].executable);
        if (written && !strcmp(written, real)) {
            return older_error(
                program, path,
                "this run writes the file: a copy under another name stays the older build", 0);
        }
    }
    Child child;
    host_start(arena, &child, (Launch){.start = {.program = real}});
    while (child.active) {
        host_events(arena, &child, 1, UINT64_MAX);
    }
    if (child.problem) {
        return older_error(program, path, NULL, child.problem);
    }
    Text rest = captured(arena, &child.output), line = {0};
    if (!passed(&child) || child.output.dropped || !next_line(&rest, &line)) {
        return older_error(
            program, path,
            "this tells no benches: `hype bench` of the older code builds one that does", 0);
    }
    OlderBuild *older = NEW(arena, OlderBuild, 1);
    *older = (OlderBuild){.executable = real};
    OldBench **tail = &older->names;
    do {
        Buffer name = {.arena = arena};
        append_readable(&name, line);
        repeat(&name, 0, 1);
        const char *shown = qualified && count
                                ? combine(arena, list[0].package->manifest.name, "/", name.data)
                                : name.data;
        if (!options->only || strstr(shown, options->only)) {
            *tail = NEW(arena, OldBench, 1);
            **tail = (OldBench){.name = name.data, .shown = shown};
            tail = &(*tail)->next;
        }
    } while (next_line(&rest, &line));
    return older;
}

static bool record(Arena *arena, Series *series, const Capture *output) {
    Text rest = captured(arena, output), next = {0}, line = {0};
    while (next_line(&rest, &next)) {
        line = next;
    }
    if (!line.length || memchr(line.data, 0, line.length)) {
        return false;
    }
    char *text = copy_text(arena, line);
    char *end = NULL;
    const double duration = strtod(text, &end);
    if (end == text || *end != ' ' || !(duration >= 0 && duration <= DBL_MAX)) {
        return false;
    }
    const char *allocations = end + 1;
    char *last = strchr(allocations, ' ');
    if (!last) {
        return false;
    }
    *last++ = 0;
    uint64_t made = 0, calls = 0;
    if (!decimal_value(allocations, &made) || !decimal_value(last, &calls) || !calls ||
        UINT64_MAX - series->allocations < made || UINT64_MAX - series->calls < calls) {
        return false;
    }
    series->times_ns[series->count++] = duration;
    series->allocations += made;
    series->calls += calls;
    return true;
}

static bool measure(Buffer *out, const Listed *listed, const char *against, Samples *samples) {
    Arena *arena = out->arena;
    uint64_t slow_ns = monotonic_ns() + UINT64_C(60000000000);
    const size_t count = against ? 2 * TURNS : TURNS;
    for (size_t i = 0; i < count; ++i) {
        const ArenaMark mark = arena_mark(arena);
        const bool older = against && (i % 4 == 0 || i % 4 == 3);
        const HostCommand start = {.program = older ? against : listed->executable,
                                   .args = &listed->test->name,
                                   .count = 1};
        Child child;
        host_start(arena, &child, (Launch){.start = start, .folder = listed->package->folder});
        while (child.active) {
            host_events(arena, &child, 1, slow_ns);
            if (child.active && monotonic_ns() >= slow_ns) {
                const char *line = combine(arena, "bench ", listed->shown, " has run for 60 s\n");
                (void)host_write(host_stream(2), (Text){line, strlen(line)});
                slow_ns = UINT64_MAX;
            }
        }
        Series *series = older ? &samples->before : &samples->now;
        if (!passed(&child) || !record(arena, series, &child.output)) {
            write_string(out, "bench ");
            write_string(out, listed->shown);
            write_string(out, older ? " ... failed in the older build\n" : " ... failed\n");
            if (passed(&child)) {
                write_string(out, "    it has timed nothing: neither `run` nor `run_on` of its "
                                  "`Bench` was called\n");
            } else {
                show_failure(out, &child);
            }
            return false;
        }
        arena_rewind(arena, mark);
    }
    return true;
}

static size_t chars(const char *name) {
    size_t count = 0;
    for (size_t at = 0; name[at]; ++count) {
        (void)scalar(name, &at);
    }
    return count;
}

int run_benches(Program *program, const OlderBuild *older, const Listed *list, size_t count) {
    Arena *arena = program->arena;
    size_t width = 0, failed = 0;
    for (size_t i = 0; i < count; ++i) {
        const size_t length = chars(list[i].shown);
        if (length > width) {
            width = length;
        }
    }
    Buffer out = {.arena = arena};
    for (size_t i = 0; i < count; ++i) {
        const Listed *listed = &list[i];
        const char *against = NULL;
        for (OldBench *bench = older ? older->names : NULL; bench; bench = bench->next) {
            if (!strcmp(bench->name, listed->test->name)) {
                bench->present = true;
                against = older->executable;
            }
        }
        Samples samples = {.against = older != NULL};
        if (!measure(&out, listed, against, &samples)) {
            ++failed;
        } else {
            write_string(&out, listed->shown);
            repeat(&out, ' ', width - chars(listed->shown));
            bench_report(&out, &samples);
        }
        if (!host_write(host_stream(1), (Text){out.data, out.length})) {
            return EXIT_FAILURE;
        }
        out.length = 0;
    }
    if (!count) {
        write_string(&out, "0 benches\n");
    }
    bool missing = false;
    for (const OldBench *bench = older ? older->names : NULL; bench; bench = bench->next) {
        if (!bench->present) {
            write_string(&out, missing ? ", " : "\nin the older build alone: ");
            write_string(&out, bench->shown);
            missing = true;
        }
    }
    if (missing) {
        write_string(&out, "\n");
    }
    if (failed) {
        write_string(&out, "\n");
        decimal(&out, failed);
        write_string(&out, " of ");
        decimal(&out, count);
        write_string(&out, count == 1 ? " bench failed\n" : " benches failed\n");
    }
    return (!out.length || host_write(host_stream(1), (Text){out.data, out.length})) && !failed
               ? EXIT_SUCCESS
               : EXIT_FAILURE;
}
