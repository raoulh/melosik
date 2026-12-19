// pacer <rate> <frame bytes> <capture> <stamps> <command> [args...]
//
// Runs <command> and copies its stdout to <capture> at <rate> frames per second, and writes one
// line per block read to <stamps>: "<first frame> <frames> <scheduled ns> <late ns> <pipe
// bytes>", times on CLOCK_MONOTONIC. <scheduled ns> is when the block's first frame leaves on
// the schedule; <late ns> is how long after its tick the block was read, waits for the writer
// to refill the pipe included; <pipe bytes> is what the writer had queued in the pipe before
// the read. Format and use: docs/software/tests.md, "Stamped captures".
//
// The pipe is shrunk to one page and nothing is read ahead, so a writer that counts a frame as
// played once it is in the pipe is ahead of the capture by at most what the pipe holds. The
// pacer makes the pipe itself: a pipe can only shrink while it holds less than the new size,
// which a writer started first may already have exceeded.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define NS 1000000000ULL
#define TICK_NS 1000000ULL
#define PIPE_BYTES 4096

static void die(const char *what) {
    fprintf(stderr, "pacer: %s: %s\n", what, strerror(errno));
    exit(1);
}

static uint64_t now_ns(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t) != 0)
        die("clock_gettime");
    return (uint64_t)t.tv_sec * NS + (uint64_t)t.tv_nsec;
}

static void sleep_until(uint64_t at) {
    struct timespec t = {.tv_sec = (time_t)(at / NS), .tv_nsec = (long)(at % NS)};
    int rc;
    while ((rc = clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &t, NULL)) == EINTR)
        ;
    if (rc != 0) {
        errno = rc;
        die("clock_nanosleep");
    }
}

static void write_all(int fd, const char *buf, size_t len) {
    while (len > 0) {
        ssize_t n = write(fd, buf, len);
        if (n < 0) {
            if (errno == EINTR)
                continue;
            die("write capture");
        }
        buf += n;
        len -= (size_t)n;
    }
}

// Waits until the pipe has data or the writer closed it; 0 at <deadline> (0: no deadline).
// A deadline already past still polls once: data that came in meanwhile is not a stall.
static int wait_data(int fd, uint64_t deadline) {
    for (;;) {
        struct pollfd p = {.fd = fd, .events = POLLIN};
        struct timespec t, *tp = NULL;
        if (deadline != 0) {
            uint64_t now = now_ns(), wait = now < deadline ? deadline - now : 0;
            t.tv_sec = (time_t)(wait / NS);
            t.tv_nsec = (long)(wait % NS);
            tp = &t;
        }
        int rc = ppoll(&p, 1, tp, NULL);
        if (rc > 0)
            return 1;
        if (rc == 0)
            return 0;
        if (errno != EINTR)
            die("poll");
    }
}

static uint64_t number(const char *s, uint64_t max) {
    char *end;
    errno = 0;
    unsigned long long v = strtoull(s, &end, 10);
    if (errno != 0 || *s == '\0' || *end != '\0' || v == 0 || v > max) {
        fprintf(stderr, "pacer: bad number %s\n", s);
        exit(2);
    }
    return v;
}

int main(int argc, char **argv) {
    if (argc < 6) {
        fprintf(stderr, "usage: pacer <rate> <frame bytes> <capture> <stamps> <command>...\n");
        return 2;
    }
    uint64_t rate = number(argv[1], 768000), fb = number(argv[2], 64);
    int cap = open(argv[3], O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0644);
    if (cap < 0)
        die(argv[3]);
    FILE *stamps = fopen(argv[4], "we");
    if (stamps == NULL)
        die(argv[4]);
    int fds[2];
    if (pipe2(fds, O_CLOEXEC) != 0)
        die("pipe");
    // The size is rounded up to whole pages: on a host with larger pages the lead would not be
    // the one the tests expect.
    int size = fcntl(fds[0], F_SETPIPE_SZ, PIPE_BYTES);
    if (size < 0)
        die("pipe size");
    if (size != PIPE_BYTES) {
        fprintf(stderr, "pacer: pipe of %d bytes, %d needed\n", size, PIPE_BYTES);
        exit(1);
    }
    pid_t child = fork();
    if (child < 0)
        die("fork");
    if (child == 0) {
        if (dup2(fds[1], 1) < 0)
            die("dup2");
        execvp(argv[5], argv + 5);
        die(argv[5]);
    }
    close(fds[1]);
    int in = fds[0];
    if (fcntl(in, F_SETFL, O_NONBLOCK) < 0)
        die("non-blocking pipe");

    static char buf[PIPE_BYTES * 4];
    uint64_t total = 0;
    for (;;) {
        // A pipe left empty for a whole tick (writer paused or late) restarts the schedule
        // once data comes back, instead of letting a backlog through unpaced.
        if (!wait_data(in, 0))
            continue;
        uint64_t base = now_ns(), tick = base, taken = 0;
        int stalled = 0;
        while (!stalled) {
            tick += TICK_NS;
            sleep_until(tick);
            uint64_t due = (uint64_t)((unsigned __int128)(tick - base) * rate / NS) * fb - taken;
            // The writer refills a one-page pipe only once the page is drained: a short read
            // within the tick is normal, and the rest is read as soon as it comes.
            while (due > 0 && !stalled) {
                uint64_t woke = now_ns();
                // Taken before the read: once it frees room the writer may refill at once,
                // and a count after it would add that refill to this block.
                int queued = 0;
                if (ioctl(in, FIONREAD, &queued) < 0)
                    die("FIONREAD");
                ssize_t n = read(in, buf, due < sizeof buf ? due : sizeof buf);
                if (n == 0) {
                    int status;
                    fclose(stamps);
                    if (waitpid(child, &status, 0) < 0)
                        die("waitpid");
                    return WIFEXITED(status) ? WEXITSTATUS(status) : 1;
                }
                if (n < 0) {
                    if (errno == EAGAIN)
                        stalled = !wait_data(in, tick + TICK_NS);
                    else if (errno != EINTR)
                        die("read");
                    continue;
                }
                write_all(cap, buf, (size_t)n);
                uint64_t first = total / fb;
                uint64_t at = base + (uint64_t)((unsigned __int128)(taken / fb) * NS / rate);
                total += (uint64_t)n;
                taken += (uint64_t)n;
                due -= (uint64_t)n;
                fprintf(stamps, "%" PRIu64 " %" PRIu64 " %" PRIu64 " %" PRIu64 " %d\n", first,
                        total / fb - first, at, woke - tick, queued);
                if (fflush(stamps) != 0)
                    die("write stamps");
            }
        }
    }
}
