#include "system.h"
#include "base/arena.h"
#include "base/bytes.h"
#include "calls.h"
#include "driver/host.h"
#include "runtime.h"
#include "sema/machine/interpret.h"
#include "sema/machine/storage.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"
#include "sema/types/layout.h"
#include "source/text.h"
#include "target/platform.h"
#include <errno.h>
#include <stdlib.h>
#include <string.h>

enum { FIRST_FILE = 3, FILES_MAX = 1024, READ_MAX = 1024 * 1024 };
struct FileSlot {
    enum { SLOT_EMPTY, SLOT_FILE, SLOT_PATH } kind;
    Arena data;
    union {
        HostFile file;
        OpenPath path;
    } as;
};

static CallError failure(int code) {
    switch (code) {
    case ENOENT:
        return IO_NOT_FOUND;
    case EACCES:
    case EPERM:
        return IO_NO_ACCESS;
    case EROFS:
        return IO_NOT_PERMITTED;
    case EEXIST:
        return IO_EXISTS;
    case ENOTDIR:
        return IO_NOT_FOLDER;
    case EISDIR:
        return IO_IS_FOLDER;
    case ENAMETOOLONG:
        return IO_NAME_TOO_LONG;
    case EINVAL:
        return IO_INVALID;
    case ENOSPC:
        return IO_NO_SPACE;
    case EPIPE:
        return IO_PIPE;
    default:
        return IO_FAILED;
    }
}
static uint64_t path_error(System *io, const char *path) {
    CallError why = failure(errno);
    if ((why == IO_NO_ACCESS || why == IO_NOT_PERMITTED) &&
        path_kind(&io->scratch.arena, path) == PATH_DIRECTORY) {
        why = IO_IS_FOLDER;
    }
    if (why == IO_NOT_FOUND) {
        char *parent = copy_text(&io->scratch.arena, (Text){.data = path, .length = strlen(path)});
        for (size_t i = strlen(parent); i > 1; i--) {
            if (parent[i - 1] != '/' && parent[i - 1] != '\\') {
                continue;
            }
            parent[i - 1] = 0;
            const PathKind kind = path_kind(&io->scratch.arena, parent);
            if (kind == PATH_FILE || kind == PATH_OTHER) {
                why = IO_NOT_FOLDER;
                break;
            }
            if (kind == PATH_DIRECTORY) {
                break;
            }
        }
    }
    return fail_call(io, why);
}
static Cells output_cells(System *io, Word dest, size_t width) {
    if (!dest.address) {
        fail_call(io, IO_BAD_ADDRESS);
    }
    if (refused(io)) {
        return (Cells){0};
    }
    return access_memory(io->storage, dest, laid_out(width, 1), MODIFY);
}
void fill_bytes(System *io, Word dest, Text bytes) {
    const Cells at = output_cells(io, dest, bytes.length);
    if (at.bytes) {
        put_bytes(at, bytes);
    }
}
void fill_number(System *io, Word dest, size_t size, uint64_t bits) {
    const Cells at = output_cells(io, dest, size);
    if (at.bytes) {
        put_number(at, size, bits);
    }
}
void fill_time(System *io, Word dest, UnixTime time) {
    unsigned char bytes[16] = {0};
    write_bits(bytes, 8, (uint64_t)time.seconds);
    write_bits(bytes + 8, 8, time.ns);
    fill_bytes(io, dest, (Text){.data = (const char *)bytes, .length = sizeof(bytes)});
}
const char *posix_path(System *io, Word arg) {
    if (!arg.address) {
        fail_call(io, IO_BAD_ADDRESS);
    }
    if (refused(io)) {
        return NULL;
    }
    const Text bytes = terminated_text(io->storage, arg, 1);
    if (!utf8_valid(bytes)) {
        fail_call(io, IO_INVALID);
    }
    if (!bytes.length) {
        fail_call(io, IO_NOT_FOUND);
    }
    return refused(io) ? NULL : from_posix(bytes.data);
}
const char *real_path(System *io, const char *path) {
    if (refused(io)) {
        return NULL;
    }
    const char *real = canonical(&io->scratch.arena, path);
    if (!real) {
        path_error(io, path);
    } else if (!utf8_valid((Text){.data = real, .length = strlen(real)})) {
        fail_call(io, IO_INVALID);
    }
    return refused(io) ? NULL : real;
}
bool change_path(System *io, const char *path, PathOperation op) {
    if (refused(io)) {
        return false;
    }
    const bool ok = op == MAKE_DIRECTORY ? host_mkdir(&io->scratch.arena, path)
                                         : host_remove(&io->scratch.arena, path);
    if (!ok) {
        path_error(io, path);
    }
    return ok;
}
bool path_info(System *io, const char *path, HostInfo *info) {
    if (refused(io)) {
        return false;
    }
    if (host_info(&io->scratch.arena, path, info)) {
        return true;
    }
    path_error(io, path);
    return false;
}

static FileSlot *vacant(System *io) {
    if (!io->files) {
        io->files = NEW(io->storage->arena, FileSlot, FILES_MAX);
        memset(io->files, 0, FILES_MAX * sizeof(*io->files));
    }
    for (size_t i = 0; i < FILES_MAX; i++) {
        FileSlot *slot = &io->files[i];
        if (slot->kind == SLOT_EMPTY) {
            slot->data.memory = io->storage->arena->memory;
            return slot;
        }
    }
    fail_call(io, IO_TOO_MANY);
    return NULL;
}
static uint64_t descriptor(const System *io, const FileSlot *slot) {
    return FIRST_FILE + (size_t)(slot - io->files);
}
static FileSlot *opened(System *io, uint64_t file) {
    const uint64_t slot = file - FIRST_FILE;
    if (!io->files || slot >= FILES_MAX || io->files[slot].kind == SLOT_EMPTY) {
        fail_call(io, IO_BAD_FILE);
    }
    return refused(io) ? NULL : &io->files[slot];
}
static void discard(FileSlot *slot) {
    if (slot->kind == SLOT_FILE) {
        host_close(slot->as.file);
    }
    arena_clear(&slot->data);
    slot->kind = SLOT_EMPTY;
}
uint64_t inspect_path(System *io, const char *path) {
    HostInfo info = {0};
    if (!path_info(io, path, &info)) {
        return 0;
    }
    FileSlot *slot = vacant(io);
    if (!slot) {
        return 0;
    }
    slot->kind = SLOT_PATH;
    slot->as.path =
        (OpenPath){.path = copy_text(&slot->data, (Text){.data = path, .length = strlen(path)})};
    return descriptor(io, slot);
}
static OpenPath *inspected(System *io, uint64_t file) {
    FileSlot *slot = opened(io, file);
    if (!slot || slot->kind != SLOT_PATH) {
        fail_call(io, IO_BAD_FILE);
        return NULL;
    }
    return &slot->as.path;
}
const char *inspected_path(System *io, uint64_t file) {
    const OpenPath *at = inspected(io, file);
    return at ? at->path : NULL;
}
void list_folder(System *io, uint64_t file) {
    OpenPath *at = inspected(io, file);
    if (!at) {
        return;
    }
    at->next = 0;
    at->entries = (Directory){0};
    if (!directory_entries(&opened(io, file)->data, at->path, &at->entries)) {
        path_error(io, at->path);
    }
}
uint64_t open_folder(System *io, const char *path) {
    const uint64_t file = inspect_path(io, path);
    if (file) {
        list_folder(io, file);
        if (refused(io)) {
            discard(&io->files[file - FIRST_FILE]);
        }
    }
    return file;
}
const char *next_name(System *io, uint64_t file) {
    OpenPath *at = inspected(io, file);
    return at && at->next < at->entries.count ? at->entries.names[at->next].text : NULL;
}
unsigned posix_kind(System *io, uint64_t file, const char *name) {
    const char *folder = inspected_path(io, file);
    HostInfo info = {0};
    if (folder && host_info(&io->scratch.arena, join(&io->scratch.arena, folder, name), &info)) {
        return (unsigned)info.mode >> 12U;
    }
    return 10;
}
void pass_name(System *io, uint64_t file) {
    OpenPath *at = inspected(io, file);
    if (at) {
        at->next++;
    }
}
uint64_t open_file(System *io, const char *path, OpenMode mode) {
    if (refused(io)) {
        return 0;
    }
    FileSlot *slot = vacant(io);
    if (!slot) {
        return 0;
    }
    if (!host_open(&io->scratch.arena, path, mode, &slot->as.file)) {
        return path_error(io, path);
    }
    slot->kind = SLOT_FILE;
    return descriptor(io, slot);
}
uint64_t posix_open(System *io, const char *path, uint64_t flags, uint64_t mode) {
    if (refused(io)) {
        return 0;
    }
    if (!strcmp(path, "/dev/null")) {
        path = host_null_device();
    }
    const bool mac = io->program->target.os == OS_MACOS;
    const uint64_t create = mac ? 0x200U : 0x40U, truncate = mac ? 0x400U : 0x200U,
                   append_flag = mac ? 8U : 0x400U;
    const uint64_t close_on_exec = mac ? 0x1000000U : 0x80000U;
    const uint64_t wanted = flags & ~close_on_exec;
    if (!wanted && (!mac || flags == close_on_exec) &&
        path_kind(&io->scratch.arena, path) == PATH_DIRECTORY) {
        return open_folder(io, path);
    }
    if (wanted & ~(create | truncate | append_flag | 1U)) {
        return fail_call(io, IO_INVALID);
    }
    const OpenMode options = {.write = (flags & 1U) != 0,
                              .create = (flags & create) != 0,
                              .append = (flags & append_flag) != 0 && (flags & 1U) != 0,
                              .truncate = (flags & truncate) != 0,
                              .executable = (mode & 0111U) != 0};
    if ((!options.write && (options.create || options.truncate)) ||
        (options.truncate && options.append)) {
        return fail_call(io, IO_INVALID);
    }
    return open_file(io, path, options);
}
bool file_info(System *io, uint64_t file, HostInfo *info) {
    const FileSlot *slot = opened(io, file);
    if (!slot) {
        return false;
    }
    if (slot->kind == SLOT_PATH) {
        return path_info(io, slot->as.path.path, info);
    }
    if (host_file_info(slot->as.file, info)) {
        return true;
    }
    fail_call(io, failure(errno));
    return false;
}
bool empty_file(System *io, uint64_t file) {
    const FileSlot *slot = opened(io, file);
    if (!slot || slot->kind != SLOT_FILE) {
        fail_call(io, IO_BAD_FILE);
        return false;
    }
    if (!host_empty(slot->as.file)) {
        fail_call(io, IO_FAILED);
    }
    return !refused(io);
}
bool close_file(System *io, uint64_t file) {
    FileSlot *slot = opened(io, file);
    if (!slot) {
        return false;
    }
    discard(slot);
    return true;
}
static void end_system(System *io) {
    if (io->files) {
        for (size_t i = 0; i < FILES_MAX; i++) {
            discard(&io->files[i]);
        }
    }
    arena_clear(&io->scratch.arena);
    end_runtime(&io->host);
}
static HostFile handle(System *io, uint64_t file) {
    const FileSlot *slot = opened(io, file);
    if (!slot || slot->kind != SLOT_FILE) {
        fail_call(io, IO_BAD_FILE);
        return (HostFile){0};
    }
    return slot->as.file;
}
uint64_t read_file(System *io, const Word *args) {
    const uint64_t file = number(io, args[0]);
    const uint64_t length = number(io, args[2]);
    const HostFile stream = file ? handle(io, file) : host_stream(0);
    if (refused(io)) {
        return 0;
    }
    const size_t capacity = length < READ_MAX ? (size_t)length : READ_MAX;
    if (!io->room) {
        io->room = NEW(io->storage->arena, char, READ_MAX);
    }
    size_t count = 0;
    if (!host_read(stream, io->room, capacity, &count)) {
        return fail_call(io, failure(errno));
    }
    if (count) {
        fill_bytes(io, args[1], (Text){.data = io->room, .length = count});
    }
    return count;
}
uint64_t write_bytes(System *io, const Word *args) {
    const uint64_t file = number(io, args[0]);
    const size_t length = (size_t)number(io, args[2]);
    if (length && !args[1].address) {
        return fail_call(io, IO_BAD_ADDRESS);
    }
    Text bytes = {0};
    if (length) {
        const Cells text = access_memory(io->storage, args[1], laid_out(length, 1), OBSERVE);
        if (!check_bytes(io->storage, text, length)) {
            return 0;
        }
        bytes = (Text){.data = (const char *)text.bytes, .length = length};
    }
    const HostFile stream = file == 1 || file == 2 ? host_stream((unsigned)file) : handle(io, file);
    if (refused(io)) {
        return 0;
    }
    if (!host_write(stream, bytes)) {
        return fail_call(io, failure(errno));
    }
    return length;
}
static bool answer(void *context, External call, Word *result) {
    System *io = context;
    io->error = IO_OK;
    if (!io->scratch.arena.head) {
        (void)NEW(&io->scratch.arena, char, 1);
    }
    const ScratchMark mark = scratch_mark(&io->scratch);
    bool answered = false;
    if (call.function->intrinsic == SYSCALL) {
        answered = io->program->target.os == OS_LINUX && linux_call(io, call.args, result);
    } else if (io->program->target.os == OS_MACOS) {
        answered = mac_call(io, call, result);
    } else if (io->program->target.os == OS_WINDOWS) {
        answered = windows_call(io, call, result);
    }
    scratch_rewind(&io->scratch, mark);
    return answered && io->error != IO_UNKNOWN;
}
static void start(void *context, Storage *storage, Cells state) {
    System *io = context;
    io->storage = storage;
    start_system(io, state);
}
enum { PANICKED_STATUS = 101, UNDEFINED_STATUS = 102 };

static int status_of(const Checked *checked, Execution out) {
    Buffer *diagnostics = &checked->program->diagnostics;
    switch (out.status) {
    case FINISHED:
        return layout_of(checked->entry->result).size ? (int)*out.bytes : 0;
    case PANICKED:
        if (out.message.length) {
            append(diagnostics, (Text){.data = out.message.data, .length = out.message.length});
            write_string(diagnostics, "\n");
        } else {
            trap_text(diagnostics, out.function, out.at->at, out.trap);
        }
        return PANICKED_STATUS;
    case CALL_LIMIT:
        trap_text(diagnostics, out.function, out.at ? out.at->at : out.function->body, STACK_FULL);
        break;
    case INVALID_REFERENCE:
        if (out.at && out.at->at) {
            write_location(diagnostics, out.function, out.at->at->node->first->span);
            write_string(diagnostics, ": ");
        }
        write_string(diagnostics, "error: ");
        write_string(diagnostics, undefined_message(out.why));
        write_string(diagnostics, "\n");
        // These two are defined: the one waits for ever, and the other is a limit of the
        // interpreter.
        return out.why == RELOCKED || out.why == ADDRESS_LIMIT ? EXIT_FAILURE : UNDEFINED_STATUS;
    case NO_EXTERNAL:
        if (out.at->data.call.callee->intrinsic == SYSCALL) {
            write_string(diagnostics, "error: the interpreter answers no system call ");
            decimal(diagnostics, (size_t)out.syscall);
            write_string(diagnostics, "\n");
        } else {
            write_string(diagnostics, "error: the interpreter has no external function `");
            write_string(diagnostics, out.at->data.call.callee->name);
            write_string(diagnostics, "` of these types\n");
        }
        break;
    case NO_SHADER:
        write_string(diagnostics,
                     "error: the interpreter has no shader to give, as none is written\n");
        break;
    case OUT_OF_STEPS:
        write_string(diagnostics, "error: the interpreter ran out of steps\n");
        break;
    }
    return EXIT_FAILURE;
}

int run_program(Checked *checked, HostArguments arguments) {
    System io = {.program = checked->program, .arguments = arguments};
    if (!start_runtime(&io.host, checked->program->arena)) {
        write_string(&checked->program->diagnostics,
                     "error: the program's environment cannot be read\n");
        return EXIT_FAILURE;
    }
    const Externals externals = {.context = &io, .start = start, .answer = answer};
    const int status = status_of(checked, evaluate_mir(checked, checked->entry, &externals));
    end_system(&io);
    return status;
}
