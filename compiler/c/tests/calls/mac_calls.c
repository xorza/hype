#include "base/bytes.h"
#include "calls.h"

static void mac_stat(System *io, HostInfo info, Word dest) {
    unsigned char bytes[144] = {0};
    write_bits(bytes + 4, 2, (uint64_t)info.mode);
    write_bits(bytes + 48, 8, (uint64_t)info.modified.seconds);
    write_bits(bytes + 56, 8, info.modified.ns);
    write_bits(bytes + 96, 8, info.size);
    fill_bytes(io, dest, (Text){.data = (const char *)bytes, .length = sizeof(bytes)});
}
static void next_entry(System *io, const Word *args) {
    OpenFolder *folder = opened_folder(io, number(io, args[0]));
    if (!folder) {
        return;
    }
    const bool found = folder->next < folder->entries.count;
    if (found) {
        Buffer out = {.arena = &io->scratch};
        repeat(&out, 0, 21);
        write_string(&out, folder->entries.names[folder->next++].text);
        repeat(&out, 0, 1);
        fill_bytes(io, args[1], (Text){.data = out.data, .length = out.length});
    }
    fill_number(io, args[2], 8, found);
}
static bool mac_i32(System *io, External call, Word *result) {
    const Word *a = call.args;
    HostInfo info = {0};
    if (named(call, "clock_gettime", 2)) {
        if (number(io, a[0]) == 0) {
            fill_time(io, a[1], wall_clock());
        } else {
            fail_call(io, IO_INVALID);
        }
    } else if (named(call, "close", 1) || named(call, "closedir", 1)) {
        close_file(io, number(io, a[0]));
    } else if (named(call, "open", 3)) {
        const uint64_t flags = number(io, a[1]), mode = number(io, a[2]);
        result->bits = posix_open(io, posix_path(io, a[0]), flags, mode);
    } else if (named(call, "mkdir", 2)) {
        change_path(io, posix_path(io, a[0]), MAKE_DIRECTORY);
    } else if (named(call, "unlink", 1)) {
        change_path(io, posix_path(io, a[0]), DELETE_FILE);
    } else if (named(call, "readdir_r", 3)) {
        next_entry(io, a);
    } else if (named(call, "stat", 2)) {
        if (path_info(io, posix_path(io, a[0]), &info)) {
            mac_stat(io, info, a[1]);
        }
    } else if (named(call, "fstat", 2)) {
        if (file_info(io, number(io, a[0]), &info)) {
            mac_stat(io, info, a[1]);
        }
    } else {
        return false;
    }
    return true;
}
bool mac_call(System *io, External call, Word *result) {
    const Word *a = call.args;
    const bool variadic = variadic_function(call.function);
    if (variadic != named(call, "open", 3)) {
        return false;
    }
    if (named(call, "__error", 0) &&
        (call.function->result.kind == RAW_PTR || call.function->result.kind == MUT_PTR)) {
        *result = io->mac_error;
    } else if (returns_integer(call, "i32")) {
        if (!mac_i32(io, call, result)) {
            return false;
        }
    } else if (returns_integer(call, "isize") && named(call, "write", 3)) {
        result->bits = write_bytes(io, a);
    } else if (returns_integer(call, "isize") && named(call, "read", 3)) {
        result->bits = read_file(io, a);
    } else if (returns_integer(call, "u64") && named(call, "clock_gettime_nsec_np", 1)) {
        const uint64_t clock = number(io, a[0]);
        result->bits = clock == 8 ? elapsed_ns(io) : clock == 12 ? host_times().processor_ns : 0;
    } else if (returns_integer(call, "usize") && named(call, "opendir", 1)) {
        result->bits = read_folder(io, posix_path(io, a[0]));
    } else if (returns_integer(call, "usize") && named(call, "realpath", 2)) {
        const char *real = real_path(io, posix_path(io, a[0]));
        if (real) {
            const char *path = to_posix(&io->scratch, real);
            fill_bytes(io, a[1], (Text){.data = path, .length = strlen(path) + 1});
            result->bits = 1;
        }
    } else {
        return false;
    }
    if (io->error) {
        const Cells address = access_memory(io->storage, io->mac_error, laid_out(4, 4), MODIFY);
        if (!io->storage->fault) {
            put_number(address, 4, io->error == IO_NAME_TOO_LONG ? 63U : (unsigned)io->error);
        }
        result->bits = returns_integer(call, "usize") ? 0 : UINT64_MAX;
    }
    return true;
}
