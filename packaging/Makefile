# Build installation packages of expectb: a .deb for Ubuntu (and Debian)
# and an .rpm for Fedora. Both are binary packages of the release build
# of the expectb command and its man page, and both can be built on
# either distribution: the tools they need, and where to get them, are
# listed under "Required tools" in ../README.md.
#
# The binary is linked against the C library of the system it is built
# on, so build a package on the oldest release it should install on.
#
# The packages are written to ../target/packages.

TOP = ..
WORK = $(TOP)/target/packaging
OUT = $(TOP)/target/packages

VERSION := $(shell sed -n 's/^version *= *"\(.*\)"/\1/p' \
		$(TOP)/expectb-cmd/Cargo.toml | head -1)
DEB_ARCH := $(shell dpkg --print-architecture 2>/dev/null || \
		uname -m | sed 's/x86_64/amd64/; s/aarch64/arm64/')

# Who the .deb names as its maintainer; set it to override
MAINTAINER ?= $(shell git config user.name) <$(shell git config user.email)>

BIN = $(TOP)/target/release/expectb-all
MAN1 = $(TOP)/expectb-cmd/docs/expectb.1
LICENSES = $(TOP)/LICENSE-APACHE $(TOP)/LICENSE-MIT

DEB_ROOT = $(WORK)/deb/root
DEB_DOC = $(DEB_ROOT)/usr/share/doc/expectb
DEB = $(OUT)/expectb_$(VERSION)_$(DEB_ARCH).deb

RPM_TOP = $(abspath $(WORK)/rpm/top)
RPM_ROOT = $(abspath $(WORK)/rpm/root)

.PHONY: all
all: deb rpm

# The release build of the command, stripped as packages expect
.PHONY: binary
binary:
	cd $(TOP) && CARGO_PROFILE_RELEASE_STRIP=true \
		cargo build --release -p expectb-all

# Copy the command and its man page into the tree in $(ROOT)
.PHONY: stage
stage:
	install -D -m 755 $(BIN) $(ROOT)/usr/bin/expectb
	install -d $(ROOT)/usr/share/man/man1
	gzip -9n <$(MAN1) >$(ROOT)/usr/share/man/man1/expectb.1.gz
	install -D -m 644 $(TOP)/README.md $(ROOT)/usr/share/doc/expectb/README.md
	chmod -R u=rwX,go=rX $(ROOT)

# The .deb. Its library dependencies come from dpkg-shlibdeps where that
# can look them up, as on Ubuntu, and are just the C library elsewhere;
# control.in adds netbase, for /etc/protocols.
.PHONY: deb
deb: binary
	rm -rf $(WORK)/deb
	$(MAKE) -s stage ROOT=$(DEB_ROOT)
	install -m 644 deb/copyright $(LICENSES) $(DEB_DOC)
	mkdir -p $(WORK)/deb/debian $(DEB_ROOT)/DEBIAN $(OUT)
	touch $(WORK)/deb/debian/control
	depends=$$(cd $(WORK)/deb && \
		dpkg-shlibdeps -O root/usr/bin/expectb 2>/dev/null | \
		sed -n 's/^shlibs:Depends=//p'); \
	sed -e 's/@VERSION@/$(VERSION)/' -e 's/@ARCH@/$(DEB_ARCH)/' \
	    -e 's/@MAINTAINER@/$(MAINTAINER)/' \
	    -e "s/@DEPENDS@/$${depends:-libc6}/" \
	    deb/control.in >$(DEB_ROOT)/DEBIAN/control
	chmod -R u=rwX,go=rX $(DEB_ROOT)
	dpkg-deb --root-owner-group --build $(DEB_ROOT) $(DEB)

# The .rpm
.PHONY: rpm
rpm: binary
	rm -rf $(WORK)/rpm
	$(MAKE) -s stage ROOT=$(RPM_ROOT)
	install -d $(RPM_ROOT)/usr/share/licenses/expectb $(OUT)
	install -m 644 $(LICENSES) $(RPM_ROOT)/usr/share/licenses/expectb
	rpmbuild -bb --quiet \
		--define "_topdir $(RPM_TOP)" \
		--define "_dbpath $(RPM_TOP)/db" \
		--define "pkgversion $(VERSION)" \
		--define "stagedir $(RPM_ROOT)" \
		rpm/expectb.spec
	cp $(RPM_TOP)/RPMS/*/expectb-$(VERSION)-*.rpm $(OUT)

# The .rpm and the .deb, built in Fedora and Ubuntu containers, so each
# is linked against its distribution's C library and built with its
# cargo, from any distribution with a container tool. The container is
# removed after the build. The tcs-xtce checkout beside expectb's, which
# the command reads XTCE with until tcs-xtce is on crates.io, is mounted
# where the copy the container builds from finds it, /tcs-xtce.
CONTAINER ?= podman
TCS_XTCE ?= $(abspath $(TOP)/../tcs-xtce)
FEDORA_IMAGE ?= registry.fedoraproject.org/fedora:latest
UBUNTU_IMAGE ?= docker.io/library/ubuntu:latest

.PHONY: rpm-fedora
rpm-fedora:
	mkdir -p $(OUT)
	$(CONTAINER) run --rm \
		--volume $(abspath $(TOP)):/src:ro \
		--volume $(TCS_XTCE):/tcs-xtce:ro \
		--volume $(abspath $(OUT)):/out \
		$(FEDORA_IMAGE) /src/packaging/rpm/build-in-container

# The container has no git config of its own to take the maintainer from
.PHONY: deb-ubuntu
deb-ubuntu:
	mkdir -p $(OUT)
	$(CONTAINER) run --rm \
		--volume $(abspath $(TOP)):/src:ro \
		--volume $(TCS_XTCE):/tcs-xtce:ro \
		--volume $(abspath $(OUT)):/out \
		--env MAINTAINER='$(MAINTAINER)' \
		$(UBUNTU_IMAGE) /src/packaging/deb/build-in-container

.PHONY: clean
clean:
	rm -rf $(WORK) $(OUT)
