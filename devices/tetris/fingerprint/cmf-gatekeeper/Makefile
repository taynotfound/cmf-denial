# phonewave's Trustonic Gatekeeper worker, built against this kernel's Kinibi
# uapi: its struct mc_ioctl_buffer carries tag and handle (FF-A), so MC_IO_MAP
# has another size than in phonewave's copy of mc_user.h and the driver
# rejects that one.
#   make PW=<phonewave>/services/fingerprint MC=<kernel>/drivers-oot/kinibi-mobicore/public
#   make install
PW ?= ../../../../refs/phonewave/services/fingerprint
MC ?= ../../../../out/kernel/cmf-src/drivers-oot/kinibi-mobicore/public
CFLAGS ?= -std=gnu11 -Wall -Wextra -Werror -O2
DEST ?= /usr/lib/phonewave-fingerprint

cmf-gatekeeper-worker: $(PW)/gatekeeper/gatekeeper-worker.c $(PW)/gatekeeper/gatekeeper-trustonic.c
	mkdir -p g3s/trustonic gatekeeper
	cp $(MC)/mc_user.h g3s/trustonic/
	cp $^ $(PW)/gatekeeper/gatekeeper-backend.h gatekeeper/
	# tcilen: the same field, named tci_len in this kernel's header
	$(CC) $(CFLAGS) -DGATEKEEPER_STATE_DIRECTORY='"/var/lib/trustonic-gatekeeper"' -Dtcilen=tci_len \
		gatekeeper/gatekeeper-worker.c gatekeeper/gatekeeper-trustonic.c -o $@

install: cmf-gatekeeper-worker
	install -Dm755 cmf-gatekeeper-worker $(DESTDIR)$(DEST)/cmf-gatekeeper-worker

.PHONY: install
