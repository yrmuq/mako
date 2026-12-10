# SPDX-License-Identifier: GPL-3.0-only

host_library() {
    # AppImage pkg2appimage excludelist and the host graphics stack.
    case "$1" in
        libc.so*|libm.so*|libdl.so*|libpthread.so*|librt.so*|libresolv.so*|libutil.so*|ld-linux*|\
        libanl.so*|libBrokenLocale.so*|libcidn.so*|libmvec.so*|libnss_*.so*|libthread_db.so*|\
        libasound.so*|libcom_err.so*|libgmp.so*|libgpg-error.so*|libICE.so*|libSM.so*|\
        libusb-1.0.so*|libuuid.so*|libjack.so*|libfribidi.so*|libpipewire-*.so*|libxcb-dri*.so*|\
        libgcc_s.so*|libstdc++.so*|libfontconfig.so*|libfreetype.so*|libharfbuzz.so*|libexpat.so*|\
        libz.so*|libbz2.so*|libpng16.so*|libbrotli*.so*|libwayland-*.so*|\
        libX11*.so*|libxcb.so*|libxkbcommon.so*|libGL*.so*|libOpenGL.so*|libEGL*.so*|\
        libglapi.so*|libdrm*.so*|libgbm*.so*|libvulkan*.so*|libgallium*.so*|*_dri.so) return 0 ;;
        *) return 1 ;;
    esac
}
