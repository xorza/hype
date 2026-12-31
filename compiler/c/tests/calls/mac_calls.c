#include "base/bytes.h"
#include "calls.h"
#include "driver/host.h"
#include "runtime.h"
#include "sema/machine/interpret.h"
#include "sema/machine/storage.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/text.h"
#include <string.h>

static void mac_stat(System *io, HostInfo info, Word dest) {
    unsigned char bytes[144] = {0};
    write_bits(bytes + 4, 2, (uint64_t)info.mode);
    write_bits(bytes + 48, 8, (uint64_t)info.modified.seconds);
    write_bits(bytes + 56, 8, info.modified.ns);
    write_bits(bytes + 96, 8, info.size);
    fill_bytes(io, dest, (Text){.data = (const char *)bytes, .length = sizeof(bytes)});
}
static void next_entry(System *io, const Word *args) {
    const uint64_t file = number(io, args[0]);
    const char *name = next_name(io, file);
    if (name) {
        Buffer out = {.arena = &io->scratch.arena};
        repeat(&out, 0, 20);
        repeat(&out, (int)posix_kind(io, file, name), 1);
        write_string(&out, name);
        repeat(&out, 0, 1);
        fill_bytes(io, args[1], (Text){.data = out.data, .length = out.length});
        pass_name(io, file);
    }
    fill_number(io, args[2], 8, name != NULL);
}
static const char *path_at(System *io, const Word *args) {
    // `AT_FDCWD`, an `i32`.
    if ((uint32_t)number(io, args[0]) != UINT32_MAX - 1U) {
        fail_call(io, IO_BAD_FILE);
    }
    return posix_path(io, args[1]);
}
static uint64_t mac_open(System *io, const Word *args) {
    const char *path = path_at(io, args);
    const uint64_t flags = number(io, args[2]), mode = number(io, args[3]);
    const uint64_t folder = 0x100000U, no_link = 0x100U, close_on_exec = 0x1000000U;
    // No link is told of, as the interpreter sees what one leads to.
    if ((flags & ~no_link) == (folder | close_on_exec)) {
        return open_folder(io, path);
    }
    return posix_open(io, path, flags, mode);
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
    } else if (named(call, "openat", 4)) {
        result->bits = mac_open(io, a);
    } else if (named(call, "mkdir", 2)) {
        change_path(io, posix_path(io, a[0]), MAKE_DIRECTORY);
    } else if (named(call, "unlinkat", 3) && !number(io, a[2])) {
        change_path(io, path_at(io, a), DELETE_FILE);
    } else if (named(call, "readdir_r", 3)) {
        next_entry(io, a);
    } else if (named(call, "fstatat", 4)) {
        if (path_info(io, path_at(io, a), &info)) {
            mac_stat(io, info, a[2]);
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
    if (variadic != named(call, "openat", 4)) {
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
    } else if (returns_integer(call, "usize") && named(call, "fdopendir", 1)) {
        // The same number stands for the file and for its names.
        result->bits = number(io, a[0]);
    } else if (call.function->result.kind == UNIT && named(call, "rewinddir", 1)) {
        list_folder(io, number(io, a[0]));
    } else if (returns_integer(call, "usize") && named(call, "realpath", 2)) {
        const char *real = real_path(io, posix_path(io, a[0]));
        if (real) {
            const char *path = to_posix(&io->scratch.arena, real);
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
