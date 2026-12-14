# Build on the phone: make && make install
CFLAGS ?= -O2 -Wall
PKGS = libpipewire-0.3 alsa sbc
DEST ?= /usr/lib/cmf

cmf-btsco: cmf-btsco.c
	$(CC) $(CFLAGS) $(shell pkg-config --cflags $(PKGS)) -o $@ $< $(shell pkg-config --libs $(PKGS)) -lpthread

install: cmf-btsco
	install -Dm755 cmf-btsco $(DESTDIR)$(DEST)/cmf-btsco

.PHONY: install
