#ifndef COUNTER_H
#define COUNTER_H

/* A module with hidden mutable state, the ordinary C way. */
void counter_add(int n);
int counter_total(void);
int counter_calls(void);
int next_id(void);

#endif
