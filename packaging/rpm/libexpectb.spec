# Binary RPMs of libexpectb's C and C++ library, packaged from files
# packaging/Makefile has already built and staged: libexpectb, the
# shared library; libexpectb-devel, what building with it needs; and
# libexpectb-static, the static library, which Fedora packages apart.
# Build them with "make rpm", which defines pkgversion and stagedir.

# The library is built by cargo, not here, so there is nothing to make
# debug information packages or build-id links from
%global debug_package %{nil}
%global _build_id_links none
# There is no %changelog to date the build from
%global source_date_epoch_from_changelog 0

Name:           libexpectb
Version:        %{pkgversion}
Release:        1%{?dist}
Summary:        C and C++ library that parses and runs expectb scripts
License:        Apache-2.0 OR MIT
URL:            https://github.com/vomlehn/expectb
# /etc/protocols, which getprotobyname(3) reads to look up socket protocols
Requires:       setup

%description
libexpectb parses and runs expectb scripts from C and C++. A script
sends bytes to an I/O object, such as a network socket, and checks the
bytes that come back, so a program can play the other end of a
byte-oriented protocol and see at once when the software it talks to
says something unexpected. The memory a script needs is allocated before
it runs. This package holds the shared library; libexpectb-devel holds
what building a program with it needs. The expectb command is delivered
as a Rust crate.

%package devel
Summary:        Development files for libexpectb
Requires:       libexpectb%{?_isa} = %{version}-%{release}

%description devel
What building a program with libexpectb needs: the header, expectb.h,
the link to the shared library, the pkg-config file, expectb.pc, and
libexpectb(3).

%package static
Summary:        Static library for libexpectb
Requires:       libexpectb-devel%{?_isa} = %{version}-%{release}

%description static
libexpectb's static library, libexpectb.a, for linking a program with
libexpectb with no shared library to install beside it.

%install
cp -a %{stagedir}/. %{buildroot}/

%files
%{_libdir}/libexpectb.so.*
%license %{_datadir}/licenses/libexpectb/LICENSE-APACHE
%license %{_datadir}/licenses/libexpectb/LICENSE-MIT

%files devel
%{_libdir}/libexpectb.so
%{_libdir}/pkgconfig/expectb.pc
%{_includedir}/expectb.h
%{_mandir}/man3/libexpectb.3.gz
%doc %{_docdir}/libexpectb-devel/README.md

%files static
%{_libdir}/libexpectb.a
