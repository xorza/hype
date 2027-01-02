#include "made_for.h"
#include "base/arena.h"
#include "source/text.h"
#include "syntax/token.h"
#include <string.h>

const MadeFor *made_for(const Token *name) {
    const MadeToken *made = made_token(name);
    return made ? made->turns : NULL;
}

const char *part_named(const MadeFor *turns, const char *name) {
    for (const MadeFor *turn = turns; turn; turn = turn->outer) {
        if (!strcmp(turn->name, name)) {
            return turn->part;
        }
    }
    return NULL;
}

static void write_turns(Buffer *out, const MadeFor *turn) {
    if (turn->outer) {
        write_turns(out, turn->outer);
    }
    write_string(out, turn->outer ? " and `" : "where `");
    write_string(out, turn->name);
    write_string(out, "` is `");
    write_string(out, turn->part);
    write_string(out, "`");
}

const char *turns_text(Arena *arena, const MadeFor *turns) {
    Buffer text = {.arena = arena};
    write_turns(&text, turns);
    return copy_text(arena, (Text){.data = text.data, .length = text.length});
}
