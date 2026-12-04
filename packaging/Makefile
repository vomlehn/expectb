# Build installation packages of libexpectb's C and C++ library: .debs
# for Ubuntu (and Debian) and .rpms for Fedora, two of each, as the
# distributions split a library:
#
#   runtime      libexpectb<series> (.deb), libexpectb (.rpm): the shared
#                library, libexpectb.so.<version>, and its soname's link
#   development  libexpectb-dev (.deb), libexpectb-devel (.rpm): the
#                link -lexpectb finds, the one header, expectb.h, a
#                pkg-config file, expectb.pc, and libexpectb(3); it needs
#                the runtime package of the same version
#   static       libexpectb.a: in libexpectb-dev, as Debian keeps a
#                static library, and in libexpectb-static (.rpm), as
#                Fedora packages one apart, needing libexpectb-devel
#
# <series> is what the soname names, 0.1 for 0.1.x. The expectb command
# isn't in them, as only its Rust crate delivers it. Both formats can be
# built on either distribution: the tools they need, and where to get
# them, are listed under "Required tools" in ../README.md.
#
# The library is linked against the C library of the system it is built
# on, so build a package on the oldest release it should install on.
#
# The packages are written to ../target/packages.

TOP = ..
CAPI = $(TOP)/libexpectb/capi
WORK = $(TOP)/target/packaging
OUT = $(TOP)/target/packages

VERSION := $(shell sed -n 's/^version *= *"\(.*\)"/\1/p' \
		$(CAPI)/Cargo.toml | head -1)
MAJOR := $(word 1,$(subst ., ,$(VERSION)))
MINOR := $(word 2,$(subst ., ,$(VERSION)))
# The release series the soname names, as libexpectb/capi/build.rs gives
# it: before 1.0, when a minor release may break what came before,
# major.minor
SERIES := $(if $(filter 0,$(MAJOR)),$(MAJOR).$(MINOR),$(MAJOR))
DEB_ARCH := $(shell dpkg --print-architecture 2>/dev/null || \
		uname -m | sed 's/x86_64/amd64/; s/aarch64/arm64/')
# Where each distribution keeps libraries: Debian's multiarch directory,
# and Fedora's %{_libdir}
DEB_LIBDIR := /usr/lib/$(shell dpkg-architecture -qDEB_HOST_MULTIARCH \
		2>/dev/null || $(CC) -print-multiarch)
RPM_LIBDIR := $(shell rpm --eval '%{_libdir}' 2>/dev/null || echo /usr/lib64)

# Who the .debs name as their maintainer; set it to override
MAINTAINER ?= $(shell git config user.name) <$(shell git config user.email)>

LICENSES = $(TOP)/LICENSE-APACHE $(TOP)/LICENSE-MIT

# The .debs: Debian names a library's runtime package after its soname
DEB_RUN_NAME = libexpectb$(SERIES)
DEB_STAGE = $(WORK)/deb/stage
DEB_RUN_ROOT = $(WORK)/deb/runtime
DEB_DEV_ROOT = $(WORK)/deb/dev
DEB_RUN = $(OUT)/$(DEB_RUN_NAME)_$(VERSION)_$(DEB_ARCH).deb
DEB_DEV = $(OUT)/libexpectb-dev_$(VERSION)_$(DEB_ARCH).deb

RPM_TOP = $(abspath $(WORK)/rpm/top)
RPM_ROOT = $(abspath $(WORK)/rpm/root)

.PHONY: all
all: deb rpm

# Install the library into the tree in $(ROOT), with its libraries in
# $(LIBDIR), and libexpectb's README in $(DOC)
.PHONY: stage
stage:
	$(MAKE) -s -C $(CAPI) install DESTDIR=$(abspath $(ROOT)) PREFIX=/usr \
		LIBDIR=$(LIBDIR)
	install -D -m 644 $(TOP)/libexpectb/README.md $(ROOT)$(DOC)/README.md
	chmod -R u=rwX,go=rX $(ROOT)

# Make a .deb's control file from one in deb, its library dependencies
# substituted for @DEPENDS@
#
#   $(1)  the control file, in deb
#   $(2)  the package's tree
#   $(3)  its library dependencies
# It is one command, so that it may follow a shell variable's assignment
define deb-control
mkdir -p $(2)/DEBIAN && \
	sed -e 's/@VERSION@/$(VERSION)/' -e 's/@ARCH@/$(DEB_ARCH)/' \
	    -e 's/@SERIES@/$(SERIES)/' -e 's/@MAINTAINER@/$(MAINTAINER)/' \
	    -e "s/@DEPENDS@/$(3)/" \
	    deb/$(1) >$(2)/DEBIAN/control
endef

# The .debs, staged once and split between the two packages, each with
# the copyright and licenses Debian wants in its own doc directory. The
# runtime package's library dependencies come from dpkg-shlibdeps where
# that can look them up, as on Ubuntu, and are just the C library
# elsewhere; control-runtime.in adds netbase, for /etc/protocols. Its
# shlibs file tells dpkg-shlibdeps, for a program linked with libexpectb,
# to depend on it, and its triggers file runs ldconfig.
.PHONY: deb
deb:
	rm -rf $(WORK)/deb
	$(MAKE) -s stage ROOT=$(DEB_STAGE) LIBDIR=$(DEB_LIBDIR) \
		DOC=/usr/share/doc/libexpectb-dev
	install -d $(DEB_RUN_ROOT)$(DEB_LIBDIR) \
		$(DEB_RUN_ROOT)/usr/share/doc/$(DEB_RUN_NAME) $(OUT)
	mv $(DEB_STAGE)$(DEB_LIBDIR)/libexpectb.so.* $(DEB_RUN_ROOT)$(DEB_LIBDIR)
	mv $(DEB_STAGE) $(DEB_DEV_ROOT)
	install -m 644 deb/copyright $(LICENSES) \
		$(DEB_RUN_ROOT)/usr/share/doc/$(DEB_RUN_NAME)
	install -m 644 deb/copyright $(LICENSES) \
		$(DEB_DEV_ROOT)/usr/share/doc/libexpectb-dev
	mkdir -p $(WORK)/deb/debian
	touch $(WORK)/deb/debian/control
	depends=$$(cd $(WORK)/deb && \
		dpkg-shlibdeps -O \
		runtime$(DEB_LIBDIR)/libexpectb.so.$(VERSION) 2>/dev/null | \
		sed -n 's/^shlibs:Depends=//p'); \
	$(call deb-control,control-runtime.in,$(DEB_RUN_ROOT),$${depends:-libc6})
	echo "libexpectb $(SERIES) $(DEB_RUN_NAME) (>= $(VERSION))" \
		>$(DEB_RUN_ROOT)/DEBIAN/shlibs
	echo "activate-noawait ldconfig" >$(DEB_RUN_ROOT)/DEBIAN/triggers
	$(call deb-control,control-dev.in,$(DEB_DEV_ROOT),)
	chmod -R u=rwX,go=rX $(DEB_RUN_ROOT) $(DEB_DEV_ROOT)
	dpkg-deb --root-owner-group --build $(DEB_RUN_ROOT) $(DEB_RUN)
	dpkg-deb --root-owner-group --build $(DEB_DEV_ROOT) $(DEB_DEV)

# The .rpms, libexpectb, libexpectb-devel and libexpectb-static, from one
# spec
.PHONY: rpm
rpm:
	rm -rf $(WORK)/rpm
	$(MAKE) -s stage ROOT=$(RPM_ROOT) LIBDIR=$(RPM_LIBDIR) \
		DOC=/usr/share/doc/libexpectb-devel
	install -d $(RPM_ROOT)/usr/share/licenses/libexpectb $(OUT)
	install -m 644 $(LICENSES) $(RPM_ROOT)/usr/share/licenses/libexpectb
	rpmbuild -bb --quiet \
		--define "_topdir $(RPM_TOP)" \
		--define "_dbpath $(RPM_TOP)/db" \
		--define "pkgversion $(VERSION)" \
		--define "stagedir $(RPM_ROOT)" \
		rpm/libexpectb.spec
	cp $(RPM_TOP)/RPMS/*/libexpectb-$(VERSION)-*.rpm \
		$(RPM_TOP)/RPMS/*/libexpectb-devel-$(VERSION)-*.rpm \
		$(RPM_TOP)/RPMS/*/libexpectb-static-$(VERSION)-*.rpm $(OUT)

# The .rpm and the .deb, built in Fedora and Ubuntu containers, so each
# is linked against its distribution's C library and built with its
# cargo, from any distribution with a container tool. The container is
# removed after the build. The tcs-xtce checkout beside expectb's, which
# libexpectb reads XTCE with until tcs-xtce is on crates.io, is mounted
# where the copy the container builds from finds it, /tcs-xtce.
CONTAINER ?= podman
TCS_XTCE ?= $(abspath $(TOP)/../tcs-xtce)
FEDORA_IMAGE ?= registry.fedoraproject.org/fedora:latest
UBUNTU_IMAGE ?= docker.io/library/ubuntu:latest
MATURIN_IMAGE ?= ghcr.io/pyo3/maturin:latest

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

# The Python package's wheel and sdist, built in maturin's manylinux2014
# container, so that the wheel installs on most Linux systems, as PyPI
# asks of a wheel; one built on the host is tagged for the host's glibc
# alone. The image's
# entry point is maturin itself, so the script is run in its place.
.PHONY: wheel-manylinux
wheel-manylinux:
	mkdir -p $(OUT)
	$(CONTAINER) run --rm \
		--volume $(abspath $(TOP)):/src:ro \
		--volume $(TCS_XTCE):/tcs-xtce:ro \
		--volume $(abspath $(OUT)):/out \
		--entrypoint /bin/sh \
		$(MATURIN_IMAGE) /src/packaging/python/build-in-container

.PHONY: clean
clean:
	rm -rf $(WORK) $(OUT)
