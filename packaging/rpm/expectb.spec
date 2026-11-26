# Binary RPM of expectb, packaged from files packaging/Makefile has
# already built and staged. Build it with "make rpm", which defines
# pkgversion and stagedir.

# The binary is built by cargo, not here, so there is nothing to make
# debug information packages or build-id links from
%global debug_package %{nil}
%global _build_id_links none
# There is no %changelog to date the build from
%global source_date_epoch_from_changelog 0

Name:           expectb
Version:        %{pkgversion}
Release:        1%{?dist}
Summary:        Low-level send/expect utility for I/O testing
License:        Apache-2.0 OR MIT
URL:            https://github.com/vomlehn/expectb
# /etc/protocols, which getprotobyname(3) reads to look up socket protocols
Requires:       setup

%description
expectb runs a script of commands that send bytes to an I/O object, such
as a network socket, and check the bytes that come back. It is meant for
testing software that speaks a byte-oriented protocol: the script plays
the other end of the conversation, and expectb exits with a failure
status as soon as the software under test says something unexpected.

%install
cp -a %{stagedir}/. %{buildroot}/

%files
%{_bindir}/expectb
%{_mandir}/man1/expectb.1.gz
%doc %{_docdir}/expectb/README.md
%license %{_datadir}/licenses/expectb/LICENSE-APACHE
%license %{_datadir}/licenses/expectb/LICENSE-MIT
