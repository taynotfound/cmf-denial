# Build on the phone, against titan2's vendor runtime (t2-hal, libdl_bio):
#   make VR=<titan2-tools>/tools/titan2-vendor-runtime TF=<titan2-fingerprint>
#   make install
# TF needs its t2-hal.o and bionic_exe.o built (make there first).
VR ?= /var/tmp/t2fpb/titan2-tools/tools/titan2-vendor-runtime
TF ?= /var/tmp/t2fpb/titan2-fingerprint
CFLAGS ?= -O2 -Wall
DEST ?= /usr/lib/phonewave-fingerprint

cmf-fp-worker: cmf-fp-worker.c
	$(CC) $(CFLAGS) -rdynamic -I$(TF)/include -I$(TF)/src -I$(VR) -I$(VR)/include \
		-o $@ $< $(TF)/t2-hal.o $(TF)/bionic_exe.o -ldl_bio -lpthread

install: cmf-fp-worker
	install -Dm755 cmf-fp-worker $(DESTDIR)$(DEST)/cmf-fp-worker

.PHONY: install
