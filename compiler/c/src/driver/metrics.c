#include "metrics.h"

static Reading reading(const Metrics *metrics) {
    return (Reading){
        .times = host_times(), .blocks = metrics->memory->blocks, .bytes = metrics->memory->bytes};
}

Metrics metrics_start(const Memory *memory) {
    Metrics metrics = {.memory = memory, .now = STAGE_LOAD};
    metrics.since = reading(&metrics);
    return metrics;
}

void stage_begin(Metrics *metrics, Stage stage) {
    const Reading now = reading(metrics), since = metrics->since;
    metrics->of[metrics->now].was_at_work = true;
    metrics->of[metrics->now].held_max = metrics->memory->held_max;
    Reading *took = &metrics->of[metrics->now].took;
    took->times.elapsed_ns += now.times.elapsed_ns - since.times.elapsed_ns;
    took->times.processor_ns += now.times.processor_ns - since.times.processor_ns;
    took->blocks += now.blocks - since.blocks;
    took->bytes += now.bytes - since.bytes;
    metrics->now = stage;
    metrics->since = now;
}

static void add_file(Metrics *metrics, const Syntax *syntax) {
    ++metrics->programs.files;
    metrics->programs.lines += syntax->file.count;
}

static bool has_member(const Program *program, const Workspace *workspace) {
    for (const Package *p = program->packages; p; p = p->next) {
        if (p->workspace == workspace) {
            return true;
        }
    }
    return false;
}

void metrics_checked(Metrics *metrics, const Checked *checked) {
    const Program *program = checked->program;
    // One is read too that lies above a package and does not list it.
    for (const Workspace *w = program->workspaces; w; w = w->next) {
        if (has_member(program, w)) {
            add_file(metrics, &w->manifest.syntax);
        }
    }
    for (const Package *p = program->packages; p; p = p->next) {
        ++metrics->programs.packages;
        metrics->programs.proven += p->proven;
        add_file(metrics, &p->manifest.syntax);
        for (const Module *m = p->modules; m; m = m->next) {
            add_file(metrics, m->syntax);
        }
    }
    for (const Function *f = checked->reached; f; f = f->next_reached) {
        ++metrics->programs.instances;
    }
}

static void field(Buffer *out, const char *name, size_t value) {
    write_string(out, " ");
    write_string(out, name);
    write_string(out, "=");
    decimal(out, value);
}

void metrics_tell(Metrics *metrics, Buffer *out) {
    static const char *const names[STAGE_COUNT] = {
        [STAGE_LOAD] = "load",     [STAGE_DECLARE] = "declare", [STAGE_CHECK] = "check",
        [STAGE_ENCODE] = "encode", [STAGE_WRITE] = "write",
    };
    stage_begin(metrics, metrics->now);
    for (size_t i = 0; i < STAGE_COUNT; ++i) {
        if (metrics->of[i].was_at_work) {
            const Reading *took = &metrics->of[i].took;
            write_string(out, "stage ");
            write_string(out, names[i]);
            write_string(out, ":");
            field(out, "us", (size_t)(took->times.elapsed_ns / 1000));
            field(out, "cpu_us", (size_t)(took->times.processor_ns / 1000));
            field(out, "blocks", took->blocks);
            field(out, "bytes", took->bytes);
            field(out, "heap_max", metrics->of[i].held_max);
            write_string(out, "\n");
        }
    }
    write_string(out, "programs:");
    field(out, "packages", metrics->programs.packages);
    field(out, "proven", metrics->programs.proven);
    field(out, "files", metrics->programs.files);
    field(out, "lines", metrics->programs.lines);
    field(out, "instances", metrics->programs.instances);
    write_string(out, "\nfiles:");
    field(out, "opened", metrics->files.opened);
    field(out, "looked_up", metrics->files.looked_up);
    field(out, "changed", metrics->files.changed);
    // This compiler keeps nothing that has to outlast a loss of power.
    field(out, "flushed", 0);
    field(out, "read_bytes", metrics->files.read_bytes);
    field(out, "written_bytes", metrics->files.written_bytes);
    write_string(out, "\n");
    const size_t memory_max = host_memory_max();
    if (memory_max) {
        write_string(out, "process:");
        field(out, "memory_max", memory_max);
        write_string(out, "\n");
    }
}
