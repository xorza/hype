#include "cases.h"
#include "base/bytes.h"
#include "base/sha256.h"
#include "calls/runtime.h"
#include <assert.h>
#include <string.h>

// These are the two streams made by std.random.CaseNumbers and the input of a test process.
enum { TRIES = 16, DRAWN = 4096, INPUT_SIZE = 65536, BUCKETS = 1024 };

static uint64_t mix(uint64_t state, uint64_t word) {
    return (((state << 5U) | (state >> 59U)) ^ word) * UINT64_C(0x517cc1b727220a95);
}

static uint64_t seed_of(const char *name) {
    const size_t length = strlen(name);
    uint64_t state = 0;
    for (size_t at = 0; at < length; at += 8) {
        const size_t size = length - at;
        state = mix(state, read_bits((const unsigned char *)name + at, size < 8 ? size : 8));
    }
    return mix(state, length);
}

Cases cases_of(const Listed *listed, const TestOptions *options) {
    const Test *test = listed->test;
    size_t width = options->jobs && options->jobs < TRIES ? options->jobs : TRIES;
    if (test->has_effects) {
        width = 1;
    }
    return (Cases){.listed = listed,
                   .seed = options->seed ? *options->seed : seed_of(test->name),
                   .count = test->count ? (uint64_t)test->count * options->times : 1,
                   .width = width};
}

static void start_range(Arena *arena, Child *child, const Cases *cases, uint64_t first,
                        uint64_t end) {
    const Listed *listed = cases->listed;
    const Test *test = listed->test;
    const char *args[4] = {test->name};
    HostCommand start = {.program = listed->executable, .args = args, .count = 1};
    if (test->count || test->draws) {
        args[1] = numeral(arena, cases->seed);
        args[2] = numeral(arena, first);
        args[3] = numeral(arena, end);
        start.count = 4;
    }
    host_start(arena, child, (Launch){.start = start, .folder = listed->package->folder});
}

void start_test(Arena *arena, Child *child, const Cases *cases) {
    start_range(arena, child, cases, 0, cases->count);
}

static uint64_t number(uint64_t seed, uint64_t nth) {
    uint64_t word = seed + (nth + 1) * UINT64_C(0x9e3779b97f4a7c15);
    word = (word ^ (word >> 30U)) * UINT64_C(0xbf58476d1ce4e5b9);
    word = (word ^ (word >> 27U)) * UINT64_C(0x94d049bb133111eb);
    return word ^ (word >> 31U);
}

typedef struct {
    size_t count;
    uint64_t words[DRAWN];
} Stream;
typedef struct {
    Stream parts[2];
} Numbers;

static void draw(Numbers *numbers, uint64_t seed, uint64_t nth) {
    for (size_t i = 0; i < 2; ++i) {
        const uint64_t initial = number(seed, 2 * nth + i);
        Stream *part = &numbers->parts[i];
        part->count = i ? INPUT_SIZE / 8 - 1 - DRAWN : DRAWN;
        for (size_t j = 0; j < part->count; ++j) {
            part->words[j] = number(initial, j);
        }
    }
}

static void copy_numbers(Numbers *to, const Numbers *from) {
    for (size_t i = 0; i < 2; ++i) {
        const Stream *part = &from->parts[i];
        to->parts[i].count = part->count;
        memcpy(to->parts[i].words, part->words, part->count * sizeof(uint64_t));
    }
}

static void trim(Numbers *numbers) {
    for (size_t i = 0; i < 2; ++i) {
        Stream *part = &numbers->parts[i];
        while (part->count && !part->words[part->count - 1]) {
            --part->count;
        }
    }
}

static bool same_numbers(const Numbers *a, const Numbers *b) {
    for (size_t i = 0; i < 2; ++i) {
        const Stream *left = &a->parts[i], *right = &b->parts[i];
        if (left->count != right->count ||
            memcmp(left->words, right->words, left->count * sizeof(uint64_t)) != 0) {
            return false;
        }
    }
    return true;
}

static Text input_of(const Numbers *numbers, unsigned char *data) {
    write_bits(data, 8, numbers->parts[0].count);
    size_t size = 8;
    for (size_t i = 0; i < 2; ++i) {
        const Stream *part = &numbers->parts[i];
        for (size_t j = 0; j < part->count; ++j) {
            assert(size <= INPUT_SIZE - 8);
            write_bits(data + size, 8, part->words[j]);
            size += 8;
        }
    }
    return (Text){(const char *)data, size};
}

static Text panic_place(Arena *arena, const Child *child) {
    const Text error = captured(arena, &child->error);
    const char target[] = ": panic: ";
    size_t start = 0;
    for (size_t i = 0; i + sizeof target - 1 <= error.length; ++i) {
        if (error.data[i] == '\n') {
            start = i + 1;
        } else if (!memcmp(error.data + i, target, sizeof target - 1)) {
            Buffer place = {.arena = arena};
            append_readable(&place, (Text){error.data + start, i - start});
            return (Text){place.data ? place.data : "", place.length};
        }
    }
    return (Text){0};
}

static bool same_failure(Arena *arena, const Child *first, const Child *child) {
    if (first->end.code != child->end.code || first->end.killed != child->end.killed) {
        return false;
    }
    if (first->end.killed || first->end.code != 101) {
        return true;
    }
    const Text a = panic_place(arena, first), b = panic_place(arena, child);
    return a.data && b.data ? a.length == b.length && !memcmp(a.data, b.data, a.length)
                            : !a.data && !b.data;
}

typedef struct Tried Tried;
struct Tried {
    unsigned char digest[32];
    Tried *next;
};
typedef struct {
    Numbers numbers;
    unsigned char bytes[INPUT_SIZE];
    Text input;
    Tried key;
    size_t place;
} Trial;
typedef struct {
    const Listed *listed;
    Arena memory;
    Trial *trials;
    size_t width, count;
    Tried *passed[BUCKETS];
    Numbers *least;
    Child outcome;
    CaseFailure failure;
    uint64_t until_ns, longest_ns;
    bool cut;
} Search;

static void keep_tail(Capture *to, const Capture *from) {
    to->kept.length = 0;
    append(&to->kept, (Text){from->kept.data, from->kept.length});
    to->dropped = from->dropped;
}

static void keep(Search *search, const Child *outcome) {
    search->outcome.end = outcome->end;
    keep_tail(&search->outcome.output, &outcome->output);
    keep_tail(&search->outcome.error, &outcome->error);
}

static size_t try_batch(Search *search) {
    const ArenaMark mark = arena_mark(&search->memory);
    Child jobs[TRIES] = {0};
    uint64_t deadlines[TRIES] = {0};
    const char *args[] = {search->listed->test->name, "numbers"};
    HostCommand start = {.program = search->listed->executable, .args = args, .count = 2};
    size_t found = SIZE_MAX;
    bool late = false;
    int problem = 0;
    size_t count = 0;
    for (; count < search->count; ++count) {
        const uint64_t now = monotonic_ns();
        if (now >= search->until_ns) {
            late = true;
            break;
        }
        deadlines[count] = now + search->longest_ns;
        host_start(&search->memory, &jobs[count],
                   (Launch){.start = start,
                            .folder = search->listed->package->folder,
                            .input = search->trials[count].input});
    }
    for (;;) {
        uint64_t until_ns = search->until_ns;
        bool running = false;
        const uint64_t now = monotonic_ns();
        for (size_t j = 0; j < count; ++j) {
            Child *job = &jobs[j];
            if (!deadlines[j]) {
                continue;
            }
            if (!job->active) {
                if (job->problem) {
                    problem = job->problem;
                } else if (j < found && same_failure(&search->memory, &search->outcome, job)) {
                    found = j;
                }
            } else if (now >= search->until_ns || j > found || now >= deadlines[j]) {
                late = late || now >= search->until_ns;
                search->cut = search->cut || (j < found && now >= deadlines[j]);
                host_stop(job);
            } else {
                if (deadlines[j] < until_ns) {
                    until_ns = deadlines[j];
                }
                running = true;
                continue;
            }
            deadlines[j] = 0;
        }
        if (!running) {
            break;
        }
        host_events(&search->memory, jobs, count, until_ns);
    }
    if (found != SIZE_MAX) {
        keep(search, &jobs[found]);
    } else if (problem) {
        search->failure.note = "no more was run to make it smaller: ";
        search->failure.problem = problem;
    } else if (late) {
        search->failure.note = "the time to make it smaller is up, 10 s for all that fail";
    }
    arena_rewind(&search->memory, mark);
    return found;
}

static size_t bucket(const Tried *key) {
    return (size_t)read_bits(key->digest, 2) % BUCKETS;
}

static void add_trial(Search *search, size_t place) {
    Trial *trial = &search->trials[search->count];
    trim(&trial->numbers);
    if (same_numbers(&trial->numbers, search->least)) {
        return;
    }
    trial->input = input_of(&trial->numbers, trial->bytes);
    unsigned char *digest = trial->key.digest;
    sha256(trial->bytes, trial->input.length, digest);
    for (const Tried *p = search->passed[bucket(&trial->key)]; p; p = p->next) {
        if (!memcmp(p->digest, digest, sizeof p->digest)) {
            return;
        }
    }
    for (size_t i = 0; i < search->count; ++i) {
        if (!memcmp(search->trials[i].key.digest, digest, sizeof trial->key.digest)) {
            return;
        }
    }
    trial->place = place;
    ++search->count;
}

static size_t first_of(Search *search) {
    if (!search->count) {
        return SIZE_MAX;
    }
    const size_t found = try_batch(search);
    for (size_t i = 0; i < search->count && i < found; ++i) {
        const Tried *key = &search->trials[i].key;
        Tried **head = &search->passed[bucket(key)];
        Tried *tried = NEW(&search->memory, Tried, 1);
        memcpy(tried->digest, key->digest, sizeof key->digest);
        tried->next = *head;
        *head = tried;
    }
    search->count = 0;
    if (found == SIZE_MAX) {
        return SIZE_MAX;
    }
    const Trial *trial = &search->trials[found];
    copy_numbers(search->least, &trial->numbers);
    return trial->place;
}

// At most 64 proper low-bit masks (including 0), followed by 64 halvings of a gap.
typedef struct {
    uint64_t words[128];
    size_t count;
} Choices;

static void offer(Choices *choices, uint64_t word) {
    for (size_t i = 0; i < choices->count; ++i) {
        if (choices->words[i] == word) {
            return;
        }
    }
    assert(choices->count < sizeof choices->words / sizeof choices->words[0]);
    choices->words[choices->count++] = word;
}

static void descend(Search *search, size_t part, size_t at) {
    Stream *stream = &search->least->parts[part];
    uint64_t from = at == SIZE_MAX ? stream->count : stream->words[at];
    uint64_t low = 0;
    Choices choices = {.count = 1};
    for (uint64_t bits = 1; bits < from; bits = (bits << 1U) | 1U) {
        offer(&choices, from & bits);
    }
    while (low < from && !search->failure.note) {
        for (uint64_t gap = from - low; gap; gap /= 2) {
            offer(&choices, from - gap);
        }
        size_t found = SIZE_MAX;
        for (size_t i = 0; i < choices.count && !search->failure.note && found == SIZE_MAX;) {
            while (search->count < search->width && i < choices.count) {
                Numbers *numbers = &search->trials[search->count].numbers;
                copy_numbers(numbers, search->least);
                Stream *changed = &numbers->parts[part];
                if (at == SIZE_MAX) {
                    changed->count = (size_t)choices.words[i];
                } else {
                    changed->words[at] = choices.words[i];
                }
                add_trial(search, i++);
            }
            found = first_of(search);
        }
        if (!found || found == SIZE_MAX) {
            return;
        }
        from = choices.words[found];
        low = choices.words[found - 1] + 1;
        choices.count = 0;
    }
}

static void leave_out(Search *search, size_t part) {
    const Stream *stream = &search->least->parts[part];
    for (size_t len = stream->count; len && !search->failure.note;
         len = len > 8 ? len / 2 : len - 1) {
        size_t end = stream->count;
        while (end >= len && !search->failure.note) {
            while (search->count < search->width && end >= len) {
                Numbers *numbers = &search->trials[search->count].numbers;
                copy_numbers(numbers, search->least);
                Stream *changed = &numbers->parts[part];
                memmove(changed->words + end - len, changed->words + end,
                        (changed->count - end) * sizeof(uint64_t));
                changed->count -= len;
                add_trial(search, end);
                end -= len > 8 ? len : 1;
            }
            const size_t found = first_of(search);
            if (found != SIZE_MAX) {
                end = stream->count < found - len ? stream->count : found - len;
            }
        }
    }
}

static void minimize(Search *search, const Cases *cases) {
    Arena *scratch = &search->memory;
    search->least = NEW(scratch, Numbers, 1);
    search->trials = NEW(scratch, Trial, search->width);
    draw(search->least, cases->seed, search->failure.number - 1);
    search->trials[0].input = input_of(search->least, search->trials[0].bytes);
    search->count = 1;
    if (try_batch(search) == SIZE_MAX) {
        if (!search->failure.note) {
            search->failure.note =
                "not made smaller, as it does not fail so by the numbers it began with alone";
        }
        return;
    }
    search->count = 0;
    trim(search->least);
    descend(search, 0, SIZE_MAX);
    descend(search, 1, SIZE_MAX);
    Numbers *before = NEW(scratch, Numbers, 1);
    do {
        copy_numbers(before, search->least);
        for (size_t part = 0; part < 2; ++part) {
            leave_out(search, part);
            const Stream *stream = &search->least->parts[part];
            for (size_t at = 0; at < stream->count && !search->failure.note; ++at) {
                descend(search, part, at);
            }
        }
    } while (!search->failure.note && !same_numbers(search->least, before));
    if (search->cut && !search->failure.note) {
        search->failure.note =
            "a try that ran far longer was stopped, so a smaller one may fail too";
    }
}

static void isolate(Search *search, const Cases *cases) {
    uint64_t first = 0, end = cases->count;
    Arena *scratch = &search->memory;
    for (;;) {
        const bool alone = end - first == 1;
        const uint64_t middle = alone ? end : first + (end - first) / 2;
        const ArenaMark mark = arena_mark(scratch);
        const uint64_t start = monotonic_ns();
        Child child;
        start_range(scratch, &child, cases, first, middle);
        while (child.active) {
            host_events(scratch, &child, 1, UINT64_MAX);
        }
        if (child.problem) {
            search->failure.note = "which case it is was not found: ";
            search->failure.problem = child.problem;
            return;
        }
        if (alone) {
            if (passed(&child)) {
                search->failure.note = "it does not fail each time";
            } else {
                const uint64_t allowance = 10 * (monotonic_ns() - start);
                search->longest_ns = allowance < 1000000000 ? 1000000000 : allowance;
                search->failure.number = first + 1;
                keep(search, &child);
            }
            return;
        }
        if (passed(&child)) {
            first = middle;
        } else {
            end = middle;
        }
        arena_rewind(scratch, mark);
    }
}

CaseFailure find_case(Arena *arena, const Cases *cases, Child *child, uint64_t *remaining_ns) {
    Search search = {
        .listed = cases->listed,
        .memory = {.exhausted = arena->exhausted},
        .width = cases->width,
        .outcome = {.output = {.kept = {.arena = arena}}, .error = {.kept = {.arena = arena}}}};
    const size_t width = host_parallelism();
    if (search.width > width) {
        search.width = width;
    }
    isolate(&search, cases);
    if (search.failure.number) {
        const uint64_t start = monotonic_ns();
        search.until_ns = start + *remaining_ns;
        minimize(&search, cases);
        const uint64_t elapsed = monotonic_ns() - start;
        *remaining_ns = elapsed >= *remaining_ns ? 0 : *remaining_ns - elapsed;
        *child = search.outcome;
    }
    arena_clear(&search.memory);
    return search.failure;
}
