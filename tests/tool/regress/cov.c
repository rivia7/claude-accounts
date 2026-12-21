/* regress.sh --record 用的：带着插桩编的辅助程序每进一个函数，在共享的文件里把它那一格记成 1（record.rs）。
   rustc 的插桩（LLVM 的 SanitizerCoverage，trace-pc-guard、pc-table）要的三个回调；一个文件大家一起写，进程被杀、exec 了别的也不丢 */
#include <fcntl.h>
#include <limits.h>
#include <mach-o/dyld.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

static uint8_t *seen;
static uint32_t count;

/* 进程一开始：给每个函数编号，从 HOME 往上找有 .cov 的目录（regress.sh 的一节、suite 的一份各有一个），把里面的 rs 映射进来。
   没有就不记 */
void __sanitizer_cov_trace_pc_guard_init(uint32_t *start, uint32_t *stop) {
	if (start == stop || *start) return;
	for (uint32_t *g = start; g < stop; g++) *g = ++count;
	char path[PATH_MAX];
	const char *home = getenv("HOME");
	if (!home || home[0] != '/' || strlen(home) + sizeof "/.cov/rs" > sizeof path) return;
	strcpy(path, home);
	for (char *end = path + strlen(path); end > path; *(end = strrchr(path, '/')) = 0) {
		struct stat st;
		strcpy(end, "/.cov");
		if (stat(path, &st) == 0 && S_ISDIR(st.st_mode)) {
			strcpy(end, "/.cov/rs");
			int fd = open(path, O_RDWR | O_CREAT | O_CLOEXEC, 0644);
			if (fd < 0) return;
			if (ftruncate(fd, count) == 0) {
				void *map = mmap(NULL, count, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
				if (map != MAP_FAILED) seen = map;
			}
			close(fd);
			return;
		}
		*end = 0;
	}
}

/* 各格是哪个函数：CCA_COV_PCS=文件 时写出它们的地址（一行一个，照编号），atos 再对到源码的哪一行 */
void __sanitizer_cov_pcs_init(const uintptr_t *beg, const uintptr_t *end) {
	const char *to = getenv("CCA_COV_PCS");
	FILE *f = to ? fopen(to, "w") : NULL;
	if (!f) return;
	for (const uintptr_t *p = beg; p < end; p += 2) fprintf(f, "0x%lx\n", (unsigned long)(p[0] - _dyld_get_image_vmaddr_slide(0)));
	fclose(f);
}

void __sanitizer_cov_trace_pc_guard(uint32_t *guard) {
	if (seen && *guard) seen[*guard - 1] = 1;
}
