#include "reflected.h"

void advance(Expansion *item) {
    if (item->original) {
        ++item->prefix;
        item->node = item->node->next;
    } else if (item->next) {
        *item = *item->next;
    } else {
        item->node = NULL;
    }
}
