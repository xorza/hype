#pragma once
#include "programs.h"

Text core_version(void);
// Reads the files of the packages that are asked for and of all that they depend on, `proven` among
// them, which is known to be right. False where one cannot be read, which is told.
bool load_packages(Program *program, Graph *graph, const Request *requests, const char *proven);
// Appends what is wrong in the program, in the order of its files, and says whether that is an
// error.
bool report_errors(Program *program);
