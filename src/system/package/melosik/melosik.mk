################################################################################
#
# melosik
#
################################################################################

# The app is built by the project's Rust container (one toolchain for tests, CI and image):
# this package only installs it, with the libraries it links and its board config.
MELOSIK_VERSION = local
MELOSIK_SITE = $(BR2_EXTERNAL_MELOSIK_PATH)/melosik
MELOSIK_SITE_METHOD = local
MELOSIK_LICENSE = GPL-3.0-or-later
MELOSIK_DEPENDENCIES = alsa-lib libinput libxkbcommon udev
MELOSIK_BOARD_CONFIG ?= enclosure-a.toml

define MELOSIK_INSTALL_TARGET_CMDS
	@test -f "$(MELOSIK_BINARY)" || { echo "MELOSIK_BINARY: no app binary at '$(MELOSIK_BINARY)'"; exit 1; }
	$(INSTALL) -D -m 0755 $(MELOSIK_BINARY) $(TARGET_DIR)/usr/bin/melosik
	$(INSTALL) -D -m 0644 $(@D)/$(MELOSIK_BOARD_CONFIG) $(TARGET_DIR)/etc/melosik/melosik.toml
endef

$(eval $(generic-package))
