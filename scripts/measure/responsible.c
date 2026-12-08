// Prints "<pid> <responsible pid>" for each pid given. macOS starts WebKit
// helpers (WebContent, Networking, GPU) through launchd, so their parent is
// pid 1; the "responsible" pid is the app that asked for them, the same
// link Activity Monitor uses. Built by lib.sh with the Command Line Tools.
#include <stdio.h>
#include <stdlib.h>
#include <sys/types.h>

extern pid_t responsibility_get_pid_responsible_for_pid(pid_t);

int main(int argc, char **argv) {
    for (int i = 1; i < argc; i++) {
        pid_t pid = (pid_t)atoi(argv[i]);
        printf("%d %d\n", pid, responsibility_get_pid_responsible_for_pid(pid));
    }
    return 0;
}
