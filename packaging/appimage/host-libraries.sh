# SPDX-License-Identifier: GPL-3.0-only

host_library() {
    case "$1" in
        libc.so*|libm.so*|libdl.so*|libpthread.so*|librt.so*|libresolv.so*|libutil.so*|ld-linux*|\
        libgcc_s.so*|libstdc++.so*|libfontconfig.so*|libfreetype.so*|libexpat.so*|\
        libz.so*|libbz2.so*|libpng16.so*|libbrotli*.so*|libwayland-*.so*|\
        libX11*.so*|libxcb.so*|libxkbcommon.so*|libGL*.so*|libOpenGL.so*|libEGL*.so*|\
        libglapi.so*|libdrm*.so*|libgbm*.so*|libvulkan*.so*|libgallium*.so*|*_dri.so) return 0 ;;
        *) return 1 ;;
    esac
}
