#define _GNU_SOURCE
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <linux/videodev2.h>
#include <poll.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/timerfd.h>
#include <time.h>
#include <unistd.h>

#define WIDTH 640
#define HEIGHT 480
#define FRAME (WIDTH * HEIGHT * 2)
#define MAX_BUFFERS 8
#define NEXT(name) ((__typeof__(&name))dlsym(RTLD_NEXT, #name))

static int camera = -1;
static unsigned char *memory[MAX_BUFFERS];
static unsigned queue[MAX_BUFFERS], queued, taken;

static const char *folder(void) {
    const char *d = getenv("JEJEG_TEST_WEBCAM");
    return d ? d : "/nonexistent";
}

static int is_webcam(const char *path) { return !strncmp(path, "/dev/video", 10); }

static const char *redirect(const char *path, char *out) {
    static const char list[] = "/sys/class/video4linux";
    if (strncmp(path, list, sizeof list - 1)) return path;
    snprintf(out, PATH_MAX, "%s/devices%s", folder(), path + sizeof list - 1);
    return out;
}

static void note(const char *what) {
    char path[PATH_MAX];
    snprintf(path, sizeof path, "%s/log", folder());
    int fd = NEXT(open)(path, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600);
    if (fd < 0) return;
    if (write(fd, what, strlen(what)) < 0) abort();
    NEXT(close)(fd);
}

static int start(const char *path) {
    char device[PATH_MAX];
    snprintf(device, sizeof device, "%s/devices/%s", folder(), path + 5);
    if (access(device, F_OK)) { errno = ENOENT; return -1; }
    if (camera >= 0) { errno = EBUSY; return -1; }
    const char *slow = getenv("JEJEG_TEST_WEBCAM_DELAY_MS");
    if (slow) usleep(atoi(slow) * 1000);
    camera = timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC);
    struct itimerspec every = {{0, 33333333}, {0, 33333333}};
    timerfd_settime(camera, 0, &every, NULL);
    queued = taken = 0;
    note("on\n");
    return camera;
}

static int open_any(const char *name, const char *path, int flags, mode_t mode) {
    char other[PATH_MAX];
    if (is_webcam(path)) return start(path);
    return ((int (*)(const char *, int, ...))dlsym(RTLD_NEXT, name))(redirect(path, other), flags, mode);
}

#define OPEN(name)                                                   \
    int name(const char *path, int flags, ...) {                     \
        va_list a;                                                   \
        va_start(a, flags);                                          \
        mode_t mode = flags & (O_CREAT | O_TMPFILE) ? va_arg(a, mode_t) : 0; \
        va_end(a);                                                   \
        return open_any(#name, path, flags, mode);                   \
    }
OPEN(open)
OPEN(open64)

DIR *opendir(const char *path) {
    char other[PATH_MAX];
    return NEXT(opendir)(redirect(path, other));
}

int close(int fd) {
    if (fd >= 0 && fd == camera) { camera = -1; note("off\n"); }
    return NEXT(close)(fd);
}

static void *map(const char *name, void *at, size_t size, int prot, int flags, int fd, off_t offset) {
    void *(*real)(void *, size_t, int, int, int, off_t) = dlsym(RTLD_NEXT, name);
    if (fd < 0 || fd != camera) return real(at, size, prot, flags, fd, offset);
    return memory[offset / FRAME] = real(NULL, size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
}
void *mmap(void *at, size_t size, int prot, int flags, int fd, off_t offset) { return map("mmap", at, size, prot, flags, fd, offset); }
void *mmap64(void *at, size_t size, int prot, int flags, int fd, off_t offset) { return map("mmap64", at, size, prot, flags, fd, offset); }

static void show(unsigned char *to) {
    char path[PATH_MAX], name[8][64];
    int ms[8], n = 0, total = 0;
    snprintf(path, sizeof path, "%s/scene", folder());
    FILE *f = fopen(path, "re");
    while (f && n < 8 && fscanf(f, "%63s %d", name[n], &ms[n]) == 2) total += ms[n++];
    if (f) fclose(f);
    if (!total) { memset(to, 128, FRAME); return; }
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    long at = (now.tv_sec * 1000 + now.tv_nsec / 1000000) % total;
    int i = 0;
    while (at >= ms[i]) at -= ms[i++];
    snprintf(path, sizeof path, "%s/frames/%s", folder(), name[i]);
    int fd = NEXT(open)(path, O_RDONLY | O_CLOEXEC);
    if (fd < 0 || read(fd, to, FRAME) != FRAME) abort();
    NEXT(close)(fd);
}

static int answer(unsigned long request, void *data) {
    struct v4l2_buffer *b = data;
    switch (request) {
    case VIDIOC_S_FMT: {
        struct v4l2_format *f = data;
        f->fmt.pix.width = WIDTH;
        f->fmt.pix.height = HEIGHT;
        f->fmt.pix.pixelformat = getenv("JEJEG_TEST_WEBCAM_MJPEG") ? V4L2_PIX_FMT_MJPEG : V4L2_PIX_FMT_YUYV;
        f->fmt.pix.bytesperline = WIDTH * 2;
        f->fmt.pix.sizeimage = FRAME;
        return 0;
    }
    case VIDIOC_REQBUFS: return 0;
    case VIDIOC_QUERYBUF:
        b->length = FRAME;
        b->m.offset = b->index * FRAME;
        return 0;
    case VIDIOC_STREAMON: return 0;
    case VIDIOC_QBUF:
        if (queued - taken >= MAX_BUFFERS) { errno = EINVAL; return -1; }
        queue[queued++ % MAX_BUFFERS] = b->index;
        return 0;
    case VIDIOC_DQBUF: {
        unsigned long long ticks;
        if (queued == taken) { errno = EINVAL; return -1; }
        if (read(camera, &ticks, sizeof ticks) != sizeof ticks) return -1;
        b->index = queue[taken++ % MAX_BUFFERS];
        b->bytesused = FRAME;
        b->flags = 0;
        show(memory[b->index]);
        return 0;
    }
    }
    errno = ENOTTY;
    return -1;
}

int ioctl(int fd, unsigned long request, ...) {
    va_list a;
    va_start(a, request);
    void *data = va_arg(a, void *);
    va_end(a);
    if (fd >= 0 && fd == camera) return answer(request, data);
    return NEXT(ioctl)(fd, request, data);
}
