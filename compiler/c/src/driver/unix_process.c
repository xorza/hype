#include "calls/runtime.h"
#include "process.h"
#include "unix.h"
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <spawn.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

struct Running {
    pid_t pid;
    int streams[3];
    bool ready[3];
    Text input;
};

static bool spawn(Arena *arena, HostCommand start, posix_spawn_file_actions_t *actions,
                  pid_t *pid) {
    char **args = (char **)NEW(arena, char *, start.count + 2);
    args[0] = copy_text(arena, (Text){start.program, strlen(start.program)});
    for (size_t i = 0; i < start.count; ++i) {
        args[i + 1] = copy_text(arena, (Text){start.args[i], strlen(start.args[i])});
    }
    args[start.count + 1] = NULL;
    posix_spawnattr_t attr;
    int error = posix_spawnattr_init(&attr);
    if (!error) {
        sigset_t reset;
        sigemptyset(&reset);
        sigaddset(&reset, SIGPIPE);
        error = posix_spawnattr_setsigdefault(&attr, &reset);
        if (!error) {
            error = posix_spawnattr_setflags(&attr, POSIX_SPAWN_SETSIGDEF);
        }
        if (!error) {
            error = posix_spawnp(pid, args[0], actions, &attr, args, unix_environment());
        }
        posix_spawnattr_destroy(&attr);
    }
    if (error) {
        errno = error;
        return false;
    }
    return true;
}

static bool wait_for(pid_t pid, Ended *end, int flags) {
    int status = 0;
    pid_t result = 0;
    do {
        result = waitpid(pid, &status, flags);
    } while (result < 0 && errno == EINTR);
    if (!result) {
        errno = 0;
        return false;
    }
    if (result < 0) {
        return false;
    }
    if (WIFSIGNALED(status)) {
        *end = (Ended){.code = (uint32_t)WTERMSIG(status), .killed = true};
    } else {
        *end = (Ended){.code = (uint32_t)WEXITSTATUS(status)};
    }
    return true;
}

bool host_run(Arena *arena, HostCommand start, Ended *end) {
    pid_t pid = 0;
    return spawn(arena, start, NULL, &pid) && wait_for(pid, end, 0);
}

static void discard(int *fd) {
    if (*fd >= 0) {
        close(*fd);
        *fd = -1;
    }
}

static void release(Running *run) {
    for (size_t i = 0; i < 3; ++i) {
        discard(&run->streams[i]);
    }
}

static int connect_stream(posix_spawn_file_actions_t *actions, int which, int *here, int *there) {
    int pair[2];
    if (pipe(pair)) {
        return errno;
    }
    *here = pair[which == STDIN_FILENO ? 1 : 0];
    *there = pair[which == STDIN_FILENO ? 0 : 1];
    if (fcntl(*here, F_SETFD, FD_CLOEXEC) < 0 || fcntl(*there, F_SETFD, FD_CLOEXEC) < 0 ||
        fcntl(*here, F_SETFL, O_NONBLOCK) < 0) {
        return errno;
    }
    return posix_spawn_file_actions_adddup2(actions, *there, which);
}

void host_start(Arena *arena, Child *child, Launch launch) {
    *child = (Child){.output = {.kept = {.arena = arena}}, .error = {.kept = {.arena = arena}}};
    Running *run = NEW(arena, Running, 1);
    *run = (Running){.streams = {-1, -1, -1}, .input = launch.input};
    int ends[] = {-1, -1, -1};
    posix_spawn_file_actions_t actions;
    int error = posix_spawn_file_actions_init(&actions);
    if (!error) {
        if (launch.folder && *launch.folder) {
            error = posix_spawn_file_actions_addchdir_np(&actions, launch.folder);
        }
        for (int i = 0; i < 3 && !error; ++i) {
            error = connect_stream(&actions, i, &run->streams[i], &ends[i]);
        }
        // A child can exit before taking all the input. It receives the default disposition.
        if (!error && (signal(SIGPIPE, SIG_IGN) == SIG_ERR ||
                       !spawn(arena, launch.start, &actions, &run->pid))) {
            error = errno;
        }
        posix_spawn_file_actions_destroy(&actions);
    }
    for (size_t i = 0; i < 3; ++i) {
        discard(&ends[i]);
    }
    if (error) {
        release(run);
        child->problem = error;
    } else {
        if (!run->input.length) {
            discard(&run->streams[0]);
        }
        child->active = run;
    }
}

void host_stop(Child *child) {
    Running *run = child->active;
    release(run);
    kill(run->pid, SIGKILL);
    (void)wait_for(run->pid, &child->end, 0);
    child->active = NULL;
}

static void transfer(Child *child, size_t stream) {
    Running *run = child->active;
    int *fd = &run->streams[stream];
    char room[8192];
    if (stream == 0) {
        const ssize_t size = write(*fd, run->input.data, run->input.length);
        if (size > 0) {
            run->input.data += (size_t)size;
            run->input.length -= (size_t)size;
            if (run->input.length == 0) {
                discard(fd);
            }
            return;
        }
        if (!size || errno == EPIPE) {
            discard(fd);
            return;
        }
    } else {
        const ssize_t size = read(*fd, room, sizeof room);
        if (size > 0) {
            capture_add(stream == 1 ? &child->output : &child->error, (Text){room, (size_t)size});
            return;
        }
        if (!size) {
            discard(fd);
            return;
        }
    }
    if (errno != EINTR && errno != EAGAIN) {
        child->problem = errno;
        host_stop(child);
    }
}

void host_events(Arena *scratch, Child *jobs, size_t count, uint64_t until_ns) {
    const ArenaMark mark = arena_mark(scratch);
    struct pollfd *files = NEW(scratch, struct pollfd, count * 3);
    int timeout = -1;
    if (until_ns != UINT64_MAX) {
        const uint64_t now = monotonic_ns();
        const uint64_t ms = until_ns > now ? (until_ns - now - 1) / 1000000 + 1 : 0;
        timeout = ms > INT_MAX ? INT_MAX : (int)ms;
    }
    for (size_t i = 0; i < count; ++i) {
        const Running *run = jobs[i].active;
        for (size_t j = 0; j < 3; ++j) {
            files[3 * i + j] =
                (struct pollfd){.fd = run ? run->streams[j] : -1, .events = j ? POLLIN : POLLOUT};
        }
        // A program can close its streams before it exits.
        if (run && run->streams[1] < 0 && run->streams[2] < 0 && (timeout < 0 || timeout > 5)) {
            timeout = 5;
        }
    }
    const int result = poll(files, (nfds_t)(3 * count), timeout);
    const int error = result < 0 && errno != EINTR ? errno : 0;
    for (size_t i = 0; i < count; ++i) {
        Running *run = jobs[i].active;
        if (run) {
            for (size_t j = 0; j < 3; ++j) {
                run->ready[j] = result > 0 && files[3 * i + j].revents;
            }
        }
    }
    arena_rewind(scratch, mark);
    for (size_t i = 0; i < count; ++i) {
        Child *child = &jobs[i];
        Running *run = child->active;
        if (!run) {
            continue;
        }
        if (error) {
            child->problem = error;
            host_stop(child);
            continue;
        }
        for (size_t j = 0; j < 3 && child->active; ++j) {
            if (run->ready[j]) {
                transfer(child, j);
            }
        }
        if (child->active && run->streams[1] < 0 && run->streams[2] < 0) {
            if (wait_for(run->pid, &child->end, WNOHANG)) {
                release(run);
                child->active = NULL;
            } else if (errno) {
                child->problem = errno;
                release(run);
                child->active = NULL;
            }
        }
    }
}
