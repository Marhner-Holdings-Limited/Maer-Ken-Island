# Sourced by the desktop smoke tests. Vulkan's explicit driver list takes
# precedence over system discovery, including in unprivileged installations.
has_lavapipe() (
    manifests=${VK_DRIVER_FILES:-${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.x86_64.json:/usr/share/vulkan/icd.d/lvp_icd.json}}
    IFS=:
    set -f
    for manifest in $manifests; do
        if [ -f "$manifest" ] && grep -q 'libvulkan_lvp\.so' "$manifest"; then
            exit 0
        fi
    done
    exit 1
)
