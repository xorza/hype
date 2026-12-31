#pragma once
#include "driver/graph.h"
#include "sema/program/program.h"
#include "target/platform.h"

// A package that a command is asked for.
typedef struct Request Request;
struct Request {
    Folder folder;
    Request *next;
};
typedef enum { ALL_PACKAGES, ALL_PROGRAMS, ONE_PROGRAM } Selection;

// Finds the packages that a command over `path` takes, a package's folder or a workspace's: those
// of its members, or of these the ones with a program, or itself. False where there are none, or
// more than the one that is wanted, which is told.
bool packages_for(Graph *graph, const char *path, Selection selection, Request **requests);
// Where the executable of a package goes when no path is named. Null where another member's would
// go there too, which is told.
const char *destination(Graph *graph, const Package *package, Target target);
