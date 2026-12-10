/*
 * GIVEN, part two (optional, not tested): a file moved by RDMA WRITE over
 * a reliable-connected queue pair, in C against libibverbs. It is the
 * fallback for a machine where the Rust crates will not build; the README
 * in this folder says how to use it and what to measure.
 *
 *   target:  ./rdma_write recv <port> [gid_index]
 *   writer:  ./rdma_write send <file> <target host> <port> [chunk KiB] [gid_index]
 *
 * The two exchange what each needs for the move to RTR (LID, QP number,
 * first PSN, GID) and, from the target, the address and rkey of its
 * buffer, over one TCP connection. The writer then posts RDMA WRITEs of
 * `chunk` bytes, the last one RDMA WRITE WITH_IMM carrying the length, and
 * polls its CQ; the target posts one receive and polls its CQ for the
 * IBV_WC_RECV_RDMA_WITH_IMM completion. Both print the FNV-1a 64 digest
 * of the bytes and the CPU time they used (getrusage), and tear down
 * what they made in reverse order (the checklist's step 9).
 *
 * For a lab of two machines you own, and no more: the target allocates
 * and registers as many bytes as the writer says, trusting it, and the
 * GRH's hop_limit of 1 reaches only a peer on the same link (a direct
 * cable or one switch), as in the lab.
 *
 * Build: gcc -O2 -Wall -o rdma_write rdma_write.c -libverbs
 */
#include <arpa/inet.h>
#include <errno.h>
#include <infiniband/verbs.h>
#include <inttypes.h>
#include <netdb.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define DIE(...) do { fprintf(stderr, __VA_ARGS__); fputc('\n', stderr); exit(1); } while (0)

/* What one side tells the other: all fixed-size, sent as raw bytes
 * between two machines of the same byte order. */
struct info {
    uint16_t lid;
    uint32_t qpn;
    uint32_t psn;
    union ibv_gid gid;
    uint64_t addr;
    uint32_t rkey;
    uint64_t size;
};

struct ctx {
    struct ibv_context *dev;
    struct ibv_pd *pd;
    struct ibv_cq *cq;
    struct ibv_qp *qp;
    struct ibv_mr *mr;
    char *buf;
    size_t size;
    int gid_index;
};

static uint64_t fnv1a64(const unsigned char *p, size_t n) {
    uint64_t h = 0xcbf29ce484222325ULL;
    for (size_t i = 0; i < n; i++) {
        h ^= p[i];
        h *= 0x100000001b3ULL;
    }
    return h;
}

static double now_s(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec + t.tv_nsec / 1e9;
}

static void cpu_s(double *user, double *sys) {
    struct rusage u;
    getrusage(RUSAGE_SELF, &u);
    *user = u.ru_utime.tv_sec + u.ru_utime.tv_usec / 1e6;
    *sys = u.ru_stime.tv_sec + u.ru_stime.tv_usec / 1e6;
}

static void full(int fd, void *p, size_t n, int writing) {
    char *c = p;
    while (n > 0) {
        ssize_t got = writing ? write(fd, c, n) : read(fd, c, n);
        if (got <= 0)
            DIE("the TCP exchange failed: %s", got == 0 ? "closed" : strerror(errno));
        c += got;
        n -= (size_t)got;
    }
}

/* Device, PD, CQ, the buffer registered, and an RC QP moved to INIT. */
static void open_all(struct ctx *c, int access) {
    int n;
    struct ibv_device **list = ibv_get_device_list(&n);
    if (!list || n == 0)
        DIE("no RDMA device (is rxe0 there? `rdma link show`)");
    c->dev = ibv_open_device(list[0]);
    if (!c->dev)
        DIE("ibv_open_device failed");
    fprintf(stderr, "device %s\n", ibv_get_device_name(list[0]));
    ibv_free_device_list(list);
    c->pd = ibv_alloc_pd(c->dev);
    if (!c->pd)
        DIE("ibv_alloc_pd failed: %s", strerror(errno));
    c->cq = ibv_create_cq(c->dev, 256, NULL, NULL, 0);
    if (!c->cq)
        DIE("ibv_create_cq failed: %s", strerror(errno));
    c->mr = ibv_reg_mr(c->pd, c->buf, c->size ? c->size : 1, access);
    if (!c->mr)
        DIE("ibv_reg_mr of %zu bytes failed: %s (registered memory is locked memory: see `ulimit -l`)",
            c->size, strerror(errno));
    struct ibv_qp_init_attr init = {
        .send_cq = c->cq,
        .recv_cq = c->cq,
        .qp_type = IBV_QPT_RC,
        .cap = {.max_send_wr = 128, .max_recv_wr = 4, .max_send_sge = 1, .max_recv_sge = 1},
    };
    c->qp = ibv_create_qp(c->pd, &init);
    if (!c->qp)
        DIE("ibv_create_qp failed: %s", strerror(errno));
    struct ibv_qp_attr a = {
        .qp_state = IBV_QPS_INIT,
        .pkey_index = 0,
        .port_num = 1,
        .qp_access_flags = access,
    };
    if (ibv_modify_qp(c->qp, &a, IBV_QP_STATE | IBV_QP_PKEY_INDEX | IBV_QP_PORT | IBV_QP_ACCESS_FLAGS))
        DIE("ibv_modify_qp to INIT failed");
}

/* Step 9: everything open_all made, in reverse order. */
static void close_all(struct ctx *c) {
    if (ibv_destroy_qp(c->qp) || ibv_destroy_cq(c->cq) || ibv_dereg_mr(c->mr) ||
        ibv_dealloc_pd(c->pd) || ibv_close_device(c->dev))
        DIE("tearing down failed");
    free(c->buf);
}

static struct info mine(struct ctx *c) {
    struct info i = {0};
    struct ibv_port_attr port;
    if (ibv_query_port(c->dev, 1, &port))
        DIE("ibv_query_port failed");
    i.lid = port.lid;
    i.qpn = c->qp->qp_num;
    srand48(getpid() * time(NULL));
    i.psn = lrand48() & 0xffffff;
    if (ibv_query_gid(c->dev, 1, c->gid_index, &i.gid))
        DIE("ibv_query_gid failed");
    i.addr = (uintptr_t)c->buf;
    i.rkey = c->mr->rkey;
    i.size = c->size;
    return i;
}

/* RTR with the peer's numbers, then RTS: the man page's order. */
static void connect_qp(struct ctx *c, const struct info *me, const struct info *peer) {
    struct ibv_qp_attr a = {
        .qp_state = IBV_QPS_RTR,
        .path_mtu = IBV_MTU_1024,
        .dest_qp_num = peer->qpn,
        .rq_psn = peer->psn,
        .max_dest_rd_atomic = 1,
        .min_rnr_timer = 12,
        .ah_attr = {
            .is_global = 1,
            .dlid = peer->lid,
            .port_num = 1,
            /* hop_limit 1: the peer is on the same link (see the top). */
            .grh = {.dgid = peer->gid, .sgid_index = (uint8_t)c->gid_index, .hop_limit = 1},
        },
    };
    if (ibv_modify_qp(c->qp, &a,
                      IBV_QP_STATE | IBV_QP_AV | IBV_QP_PATH_MTU | IBV_QP_DEST_QPN |
                          IBV_QP_RQ_PSN | IBV_QP_MAX_DEST_RD_ATOMIC | IBV_QP_MIN_RNR_TIMER))
        DIE("ibv_modify_qp to RTR failed");
    a.qp_state = IBV_QPS_RTS;
    a.timeout = 14;
    a.retry_cnt = 7;
    a.rnr_retry = 7;
    a.sq_psn = me->psn;
    a.max_rd_atomic = 1;
    if (ibv_modify_qp(c->qp, &a,
                      IBV_QP_STATE | IBV_QP_TIMEOUT | IBV_QP_RETRY_CNT | IBV_QP_RNR_RETRY |
                          IBV_QP_SQ_PSN | IBV_QP_MAX_QP_RD_ATOMIC))
        DIE("ibv_modify_qp to RTS failed");
}

static void report(const char *who, const struct ctx *c, double seconds, double u0, double s0) {
    double u1, s1;
    cpu_s(&u1, &s1);
    printf("%s: %zu bytes, digest %016" PRIx64 ", %.3f s, %.1f MB/s, CPU user %.3f s sys %.3f s\n",
           who, c->size, fnv1a64((unsigned char *)c->buf, c->size), seconds,
           c->size / seconds / 1e6, u1 - u0, s1 - s0);
}

static int target(int port, int gid_index) {
    double u0, s0;
    cpu_s(&u0, &s0);
    int ls = socket(AF_INET, SOCK_STREAM, 0), one = 1;
    setsockopt(ls, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    struct sockaddr_in sa = {.sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = INADDR_ANY};
    if (bind(ls, (struct sockaddr *)&sa, sizeof sa) || listen(ls, 1))
        DIE("bind or listen failed: %s", strerror(errno));
    int fd = accept(ls, NULL, NULL);
    close(ls);
    uint64_t size;
    full(fd, &size, sizeof size, 0);
    /* The writer's size, trusted: a lab of your own machines only. */
    struct ctx c = {.size = size, .gid_index = gid_index};
    c.buf = calloc(1, size ? size : 1);
    if (!c.buf)
        DIE("cannot allocate %" PRIu64 " bytes", size);
    open_all(&c, IBV_ACCESS_LOCAL_WRITE | IBV_ACCESS_REMOTE_WRITE);
    /* The receive that the WRITE WITH_IMM will complete; it needs no buffer. */
    struct ibv_recv_wr rr = {.wr_id = 1}, *bad_r;
    if (ibv_post_recv(c.qp, &rr, &bad_r))
        DIE("ibv_post_recv failed");
    struct info me = mine(&c), peer;
    full(fd, &me, sizeof me, 1);
    full(fd, &peer, sizeof peer, 0);
    connect_qp(&c, &me, &peer);
    char go = 1;
    full(fd, &go, 1, 1);
    double t0 = now_s();
    struct ibv_wc wc;
    int n;
    while ((n = ibv_poll_cq(c.cq, 1, &wc)) == 0)
        ;
    double t1 = now_s();
    if (n < 0 || wc.status != IBV_WC_SUCCESS || wc.opcode != IBV_WC_RECV_RDMA_WITH_IMM)
        DIE("completion: status %s, opcode %d", ibv_wc_status_str(wc.status), wc.opcode);
    printf("target: immediate data %u (the writer's length, low 32 bits)\n", ntohl(wc.imm_data));
    report("target", &c, t1 - t0, u0, s0);
    full(fd, &go, 1, 1);
    close(fd);
    close_all(&c);
    return 0;
}

static int writer(const char *path, const char *host, const char *port, size_t chunk, int gid_index) {
    double u0, s0;
    cpu_s(&u0, &s0);
    FILE *f = fopen(path, "rb");
    if (!f)
        DIE("%s: %s", path, strerror(errno));
    struct stat st;
    fstat(fileno(f), &st);
    struct ctx c = {.size = (size_t)st.st_size, .gid_index = gid_index};
    c.buf = malloc(c.size ? c.size : 1);
    if (!c.buf)
        DIE("cannot allocate %zu bytes", c.size);
    if (c.size && fread(c.buf, 1, c.size, f) != c.size)
        DIE("%s: short read", path);
    fclose(f);
    struct addrinfo hints = {.ai_family = AF_INET, .ai_socktype = SOCK_STREAM}, *ai;
    if (getaddrinfo(host, port, &hints, &ai))
        DIE("cannot resolve %s", host);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (connect(fd, ai->ai_addr, ai->ai_addrlen))
        DIE("connect to %s:%s failed: %s", host, port, strerror(errno));
    freeaddrinfo(ai);
    uint64_t size = c.size;
    full(fd, &size, sizeof size, 1);
    open_all(&c, IBV_ACCESS_LOCAL_WRITE);
    struct info me = mine(&c), peer;
    full(fd, &peer, sizeof peer, 0);
    full(fd, &me, sizeof me, 1);
    connect_qp(&c, &me, &peer);
    char go;
    full(fd, &go, 1, 0);

    double t0 = now_s();
    size_t chunks = c.size ? (c.size + chunk - 1) / chunk : 1, posted = 0, done = 0;
    const size_t depth = 64;
    struct ibv_wc wc[16];
    while (done < chunks) {
        while (posted < chunks && posted - done < depth) {
            size_t off = posted * chunk, len = c.size - off < chunk ? c.size - off : chunk;
            struct ibv_sge sge = {.addr = (uintptr_t)c.buf + off, .length = (uint32_t)len, .lkey = c.mr->lkey};
            struct ibv_send_wr wr = {
                .wr_id = posted,
                .sg_list = &sge,
                .num_sge = 1,
                .opcode = posted + 1 == chunks ? IBV_WR_RDMA_WRITE_WITH_IMM : IBV_WR_RDMA_WRITE,
                .send_flags = IBV_SEND_SIGNALED,
                .imm_data = htonl((uint32_t)c.size),
                .wr.rdma = {.remote_addr = peer.addr + off, .rkey = peer.rkey},
            }, *bad;
            if (ibv_post_send(c.qp, &wr, &bad))
                DIE("ibv_post_send failed: %s", strerror(errno));
            posted++;
        }
        int n = ibv_poll_cq(c.cq, 16, wc);
        if (n < 0)
            DIE("ibv_poll_cq failed");
        for (int i = 0; i < n; i++)
            if (wc[i].status != IBV_WC_SUCCESS)
                DIE("chunk %" PRIu64 ": %s", wc[i].wr_id, ibv_wc_status_str(wc[i].status));
        done += (size_t)n;
    }
    double t1 = now_s();
    full(fd, &go, 1, 0);
    printf("writer: %zu chunks of %zu bytes\n", chunks, chunk);
    report("writer", &c, t1 - t0, u0, s0);
    close(fd);
    close_all(&c);
    return 0;
}

int main(int argc, char **argv) {
    if (argc >= 3 && strcmp(argv[1], "recv") == 0)
        return target(atoi(argv[2]), argc > 3 ? atoi(argv[3]) : 1);
    if (argc >= 5 && strcmp(argv[1], "send") == 0) {
        long kib = argc > 5 ? atol(argv[5]) : 64;
        /* A chunk of 0 would divide by zero; 1 GiB is plenty for one WRITE. */
        if (kib < 1 || kib > 1024 * 1024)
            DIE("the chunk is 1 to 1048576 KiB, not %s", argv[5]);
        return writer(argv[2], argv[3], argv[4], (size_t)kib * 1024, argc > 6 ? atoi(argv[6]) : 1);
    }
    fprintf(stderr, "usage: %s recv <port> [gid_index]\n"
                    "       %s send <file> <host> <port> [chunk KiB] [gid_index]\n",
            argv[0], argv[0]);
    return 2;
}
