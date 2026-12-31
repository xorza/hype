#include "base/arena.h"
#include "driver/host.h"
#include "driver/input.h"
#include "dump.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/lexer.h"
#include "syntax/node.h"
#include "syntax/parser.h"
#include "syntax/token.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Tells what the bootstrap makes of texts, for the tests that ask it of thousands. Each stands on
// the input behind a line with its grammar, `f` or `h`, its length in bytes and its path.
typedef void (*Answer)(Syntax *s, Grammar grammar, Buffer *out);

static void counted(Buffer *out, Text text) {
    decimal(out, text.length);
    write_string(out, "\n");
    append(out, text);
}

static void facts(Syntax *s, Grammar grammar, Buffer *out) {
    (void)parse(s, grammar);
    bool block = false;
    for (size_t i = 0; i < s->count; ++i) {
        block = block || s->tokens[i].kind == T_BLOCK_START;
    }
    write_string(out, s->problem_count ? "0" : "1");
    write_string(out, block ? "1\n" : "0\n");
}

static void tree(Syntax *s, Grammar grammar, Buffer *out) {
    Buffer text = {.arena = s->arena};
    describe(s, grammar, &text);
    counted(out, (Text){.data = text.data, .length = text.length});
}

// The texts in the strings, but for those of a `panic`.
static void strings(Syntax *s, Grammar grammar, Buffer *out) {
    (void)grammar;
    lex(s);
    Buffer found = {.arena = s->arena};
    size_t count = 0;
    bool panic = false;
    for (size_t i = 0; i < s->count; ++i) {
        const Token *token = &s->tokens[i];
        if (token->kind == T_STR_START) {
            panic = i >= 2 && equals(spelling(s, token - 2), "panic");
        } else if (token->kind == T_BLOCK_TEXT) {
            counted(&found, spelling(s, token));
            ++count;
        } else if (token->kind == T_STR_TEXT && !panic) {
            Buffer text = {.arena = s->arena};
            decode_piece(s, token, &text);
            counted(&found, (Text){.data = text.data, .length = text.length});
            ++count;
        }
    }
    decimal(out, count);
    write_string(out, "\n");
    append(out, (Text){.data = found.data, .length = found.length});
}

static int answer_all(Arena *arena, const Buffer *input, Answer answer) {
    for (size_t at = 0; at < input->length;) {
        const char *line = input->data + at;
        const char *end = memchr(line, '\n', input->length - at);
        if (!end || (*line != 'f' && *line != 'h')) {
            return EXIT_FAILURE;
        }
        char *path = NULL;
        const size_t length = strtoul(line + 1, &path, 10);
        if (*path != ' ') {
            return EXIT_FAILURE;
        }
        ++path;
        at += (size_t)(end + 1 - line);
        if (length > input->length - at) {
            return EXIT_FAILURE;
        }
        const ArenaMark mark = arena_mark(arena);
        const char *name = copy_text(arena, (Text){.data = path, .length = (size_t)(end - path)});
        Syntax s = {
            .arena = arena,
            .file = source_make(arena, name, (Text){.data = input->data + at, .length = length})};
        Buffer out = {.arena = arena};
        answer(&s, *line == 'h' ? HON : MODULE, &out);
        if (fwrite(out.data, 1, out.length, stdout) != out.length) {
            return EXIT_FAILURE;
        }
        arena_rewind(arena, mark);
        at += length;
    }
    return fflush(stdout) ? EXIT_FAILURE : EXIT_SUCCESS;
}

int main(int argc, char **argv) {
    static const struct {
        const char *name;
        Answer answer;
    } answers[] = {{.name = "facts", .answer = facts},
                   {.name = "tree", .answer = tree},
                   {.name = "strings", .answer = strings}};
    Memory memory = {0};
    Arena arena = {.memory = &memory};
    if (setjmp(memory.exhausted)) {
        return EXIT_FAILURE;
    }
    const HostArguments args = host_arguments(&arena, argc, argv);
    int status = EXIT_FAILURE;
    Buffer input = {.arena = &arena};
    if (args.count == 2 && read_stream(stdin, &input) == INPUT_OK) {
        for (size_t i = 0; i < sizeof answers / sizeof *answers; ++i) {
            if (!strcmp(args.values[1], answers[i].name)) {
                status = answer_all(&arena, &input, answers[i].answer);
            }
        }
    }
    arena_clear(&arena);
    return status;
}
