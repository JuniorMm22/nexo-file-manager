# Copyright 2026 JuniorMm22
# Distributed under the terms of the GNU General Public License v3

EAPI=8

inherit desktop xdg

DESCRIPTION="Explorador de archivos al estilo de Windows 11, hecho en Rust"
HOMEPAGE="https://github.com/JuniorMm22/nexo-file-manager"
SRC_URI="
	amd64? ( https://github.com/JuniorMm22/nexo-file-manager/releases/download/v${PV}/nexo-${PV}-linux-x86_64.tar.gz )
	arm64? ( https://github.com/JuniorMm22/nexo-file-manager/releases/download/v${PV}/nexo-${PV}-linux-aarch64.tar.gz )
"

LICENSE="GPL-3+"
SLOT="0"
KEYWORDS="~amd64 ~arm64"
RESTRICT="strip"
QA_PREBUILT="usr/bin/nexo"

RDEPEND="
	>=sys-libs/glibc-2.31
	x11-libs/libxkbcommon
	media-libs/libglvnd
	dev-libs/glib:2
"

src_unpack() {
	default
	mv "${WORKDIR}"/nexo-${PV}-linux-* "${S}" || die
}

src_install() {
	local id=io.github.juniormm22.Nexo
	dobin bin/nexo
	domenu packaging/${id}.desktop
	insinto /usr/share/metainfo
	doins packaging/${id}.metainfo.xml
	newicon -s scalable assets/icon-light.svg ${id}.svg
	dodoc README.md
}
