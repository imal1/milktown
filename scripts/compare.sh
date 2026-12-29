#!/bin/bash
# Reference pixels are local test inputs only. Neither the image nor its
# crop is packaged with the editor or included in the verification archive.
set -euo pipefail
cd "$(dirname "$0")/.."
out="${BB_THREAD_STORAGE:-$PWD/target/checks}"
frames="$out/frames"
mkdir -p "$out" target
download=false
if [[ "${1:-}" == --download ]]; then
    download=true
    mkdir -p "$out/reference"
    shift
fi
inputs=("$@")
count=$#
images=()
capture=false
# Download the original PNGs from fixed revisions of Typora's sites.
# Keep cached CDN encodings only when their decoded pixels match the originals.
support_revision="c30f50a05d48395da86273764b78c517e2dcb94d"
theme_revision="a1c4d9c4cc4aae2f1005be311ec5166a525a90a4"
matches_image() {
    local digest
    digest="$(shasum -a 256 "$1"|cut -d' ' -f1)"
    [[ ",$2," == *",$digest,"* ]]
}
reference_image() {
    local key="$1" sample="$2" sha="$3" url="$4" target n
    n=${#images[@]}
    if $download; then
        target="$out/reference/$key.png"
        if [[ ! -f "$target" ]] || ! matches_image "$target" "$sha"; then
            curl --fail --silent --show-error --location --retry 2 --max-time 60 \
                "https://raw.githubusercontent.com/typora/support.typora.io/$support_revision/media/$url" -o "$target.tmp"
            if ! matches_image "$target.tmp" "$sha"; then
                echo "Unexpected $key reference. Verify its dimensions and scale." >&2
                exit 1
            fi
            mv "$target.tmp" "$target"
        fi
    else
        if (( n>=count )); then return; fi
        target="${inputs[$n]}"
        if ! matches_image "$target" "$sha"; then
            echo "Unexpected $key reference. Use the original 2x support screenshot." >&2
            exit 1
        fi
    fi
    images+=("$target")
    if [[ ! -f "$frames/$sample.png" ]]; then capture=true; fi
}
reference_image settings settings/settings-match b1a881b51356fad27c40538f3dc081f0fa743dbd4b518f8d39e20dd9b9906043,a5d3900c394cd652ddb1a4b6bd6bd089194127afe4b535d25e5fef5c945db1b7 new-1.14/show-hidden-files.png
reference_image toolbar chrome/tools a4b11dedcb2c5127d2648624a2eabb8597b3cea7fceaa407e45f2b328c96a103,d9f15d9ead0f8a50fbd9cf393c45fe55d6d11a0dd9305a5645abc0d8a0a5502b new-1.14/toolbar.png
reference_image outline chrome/outline 72c9b8d89cc07657e2d425311bd8bcfdb220c408ff4303c6e0ae260b26f4715f,ac7ddced828b693213a6ae53eff97c41c588e1f41e6fddf50e647e8ef86d1f48 outline/Screenshot%202023-05-08%20at%2023.12.26.png
reference_image code chrome/code a2c265030f0844d8f5393f232c5bfcda77eda653e9911fa5ee2a22b4e0ac046a,a13bf4ab18c1bb13c8459d8b2b80b398e700ed08275df6d4b1e185905e32699f code/react-code.png
reference_image stats chrome/stats 02abb21f28145c0cebf8bd4df97339bc7604bbe445da670f54aa0c614d7acbdf word-count/CleanShot%202019-01-04%20at%2001.08.13@2x-6535752.png
reference_image tree chrome/tree 13c83438f0c5a35080ea69ecc3e117b1637dc90d3b3bcabb51c83f4e77a34aa4 files/Screen%20Shot%202019-01-06%20at%2000.42.56.png
reference_image pin chrome/recent 4c1b7d8b65788375ce6f9415023c765d7cb5696660c9ad797818aa1e316fdf2e files/Screenshot%202023-07-04%20at%2016.42.22.png
reference_image openquick chrome/quick a205be765ce10bb60eb2d32ed9691f1c961a6f5c6447b2b464ac2dbfe3fcdc51,74e01c493a68b64a3a37f06308f9129102f992ef9703271b965b05696eb77794 files/Screen%20Shot%202019-01-24%20at%2023.39.15.png
reference_image global chrome/global bc8f3426c6bda4ebb0dc395b84d24b6986f97c93641106807342d60e99585821,9b84f307112c67b9e2764e69cd002a809d630cfd918db5b2671414d35c0ad29d files/Screen%20Shot%202019-01-06%20at%2022.18.56.png
reference_image history chrome/history 388d166b0b08e88dacfb73ab39ed205378b450c13a7805082cc4230af91a064b version-control/Snip20170228_6.png
reference_image context chrome/context 44bb8fcf7694413c8dd6f78e04091f110fb4e335ce3d54eae8d60dd7fbfc951e,ca50ee25fd15c2c5cb2da341b2032833bc518d57ca4a24ba41075b7e05797639 new-1.14/%E6%88%AA%E5%B1%8F2026-07-04%2020.28.16.png
reference_image toc chrome/toc afff81ad5024f22b8f2edc4a1bf8483ef33bdc586aa9e6bd3317d9900a86f19f,019f0417637cf01b79290e733a9d3260c98fce8913b16ae9744c55135f1a0ed6 outline/Screenshot%202023-05-09%20at%2011.15.19.png
reference_image find chrome/find ab1b2dfddba713a22d14e82b5e71fd2d5fce416bf79ebd42f56495c6f163a86b search/CleanShot%202022-05-26%20at%2016.42.17@2x.png
reference_image export4 chrome/export-pdf 3b039f9830d72248d43f3703ec966c78894a3fe1f094b653e2c59f730d7082bb,03002b201677f95827edbb389213303206db5d3240075609f620868dbe4cd446 export/Screenshot%202024-12-08%20at%2010.54.07.png
reference_image code0 chrome/markdown-prefs 493668e67bd74de1657b58fe050e394d306238d16f853157c89cb755f74c0a17 code/options.png
reference_image about-image3 chrome/image-prefs 1519b3390fe2a89ff1e0aa4916b2f2ace7c3183cc21a64ed4ef79a87efa2b16e,8d92adcf0a8ed73c8286557b3d80c91f09cf918c48dc83dd9dccf9813af3691f about-image/preferred-syntax.png
reference_image editor chrome/editor-prefs 625514c93ddc32b0f37d7310ab5d2e871fbb772a6a0dbd97adc3e87dd0f55b1c new-1.11/%E6%88%AA%E5%B1%8F2025-07-16%2020.47.13.png
reference_image latex chrome/latex-prefs a8acbfdcdf921c102b6e65377c9b785d2f5271d7819e1e16584be0166853c54f,d97f2d451629e5453616d4f8711def7da6ff0280c9b1b3eabaa3dc641807f6e4 new-1.11/%E6%88%AA%E5%B1%8F2025-07-16%2010.04.19.png
reference_image general chrome/general-prefs 8087fd23ca8c055b27e70d278d313ab2a0a8d4f9e54c455c7b8887c0beec4178,a0e4db65746953fc3cff406221dcd5e564ff2163e2137be78aaef1023dffc790 launch/Screen%20Shot%202021-12-19%20at%2022.44.45.png
reference_image appearance chrome/appearance-prefs 3e59e13103d03413282517594c4a56759c4c326004d8311b4d5120b0cc4ecf0c,bc0f6f40a843087e40b841a0951cef44258ea9912129ebdd21ccc799c4b02db7 new-97/Screen%20Shot%202020-12-05%20at%2017.01.49.png
reference_image syntax chrome/syntax bbbe18da6aad911572f3324328f2a4e7f9b5a90f40f60ad749956605d77ede9c new-1.13/reload-after-settings-change.png
reference_image welcome chrome/welcome 36a6561659f88a1c4ca9d76073eefcfb17a535ebae42cade73dff7195a34dcfd new-1.12/Screenshot%202025-09-19%20at%203.34.35%E2%80%AFPM.png
reference_image md-export chrome/md-export 2f653160e563be22e389300fca4ae716797b3b1815c3c2cba24e81b08615565c,c7530b883158e5b475fdd1d541be5561a001c99726b251f33847de6021f2bd79 reformat/Screen%20Shot%202021-03-29%20at%2023.33.47.png
count=${#images[@]}
if (( count==0 || count==2 || count==6 )); then
    echo 'Use --download, or pass the original screenshots in the order given in the README.' >&2
    exit 1
fi
if ((count>=8)) && [[ ! -f "$frames/chrome/articles.png" ]]; then capture=true; fi
if ((count>=9)) && [[ ! -f "$frames/typography/github.png" || ! -f "$frames/grids/Gothic.png" ]]; then capture=true; fi
if $capture; then bash scripts/capture.sh; fi
rm -f "$out/comparison/build-id"
xcrun swiftc -O tools/preferences_check.swift -o target/preferences-check
args=("${images[0]}" "$frames/settings/settings-match.png" "$out/comparison")
if ((count>=3)); then args+=("${images[1]}" "${images[2]}" "$frames/chrome"); fi
if ((count>=4)); then args+=("${images[@]:3}"); fi
target/preferences-check "${args[@]}"
if ((count>=9)); then
    gallery="$out/reference/themes"
    mkdir -p "$gallery"
    while read -r key sha; do
        local_image="$gallery/$key-recent.webp"
        if $download && [[ ! -f "$local_image" || "$(shasum -a 256 "$local_image"|cut -d' ' -f1)" != "$sha" ]]; then
            curl --fail --silent --show-error --location --retry 2 --max-time 60 \
                "https://themes.typora.io/assets/screenshots/$key.${sha:0:10}.webp" -o "$local_image.part"
            [[ "$(shasum -a 256 "$local_image.part"|cut -d' ' -f1)" == "$sha" ]]
            mv "$local_image.part" "$local_image"
        fi
        if [[ ! -f "$local_image" || "$(shasum -a 256 "$local_image"|cut -d' ' -f1)" != "$sha" ]]; then
            echo "Missing the original gallery image $key. Use --download to include theme comparisons." >&2
            exit 1
        fi
    done <<'GALLERY'
github 044c3693fc03c0976df5cfac2185efd6e4f9351c6ec91b15bdb31f04a3825cf7
gothic 4de7229e32094c16683a5c64dc9fef1713e3ffa61bb36437f1b9e433dabf4053
newsprint 994345b0119b7cf1525a770a67659db1abf062b8efe3fbf8d5897b60a3af9787
night 6177db0c51facc039f341b4288b98d88dface6eb75cff6b7d8449f74003422de
pixyll aa1bceb9f9561a814601df21a91fbdff7ddabf3775358596e8fae6a2072ba9c4
whitey 882d5f83302377a82cbb62d107e0704db8a985496eb37e308baef5a840d09670
GALLERY
    xcrun swiftc -O tools/theme_check.swift -o target/theme-check
    target/theme-check "$gallery" "$frames/typography" "$out/comparison"
    tables="$out/reference/tables"
    mkdir -p "$tables"
    while read -r key sha image; do
        local_image="$tables/$key.png"
        if $download && [[ ! -f "$local_image" || "$(shasum -a 256 "$local_image"|cut -d' ' -f1)" != "$sha" ]]; then
            curl --fail --silent --show-error --location --retry 2 --max-time 60 \
                "https://raw.githubusercontent.com/typora/theme.typora.io/$theme_revision/media/theme/$image" -o "$local_image.part"
            [[ "$(shasum -a 256 "$local_image.part"|cut -d' ' -f1)" == "$sha" ]]
            mv "$local_image.part" "$local_image"
        fi
        if [[ ! -f "$local_image" || "$(shasum -a 256 "$local_image"|cut -d' ' -f1)" != "$sha" ]]; then
            echo "Expected the original $key table screenshot under reference/tables." >&2
            exit 1
        fi
    done <<'TABLES'
Gothic 2383485fd104250fbd115ff670aba5e86fc52afc4112110c317170b05a88f4c6 gothic/Snip20160917_5.png
Newsprint 8770acaba7b5b15bb16a8c3e2860ca7cf1a43c4baa3a666c29458047b9558649 newsprint/3.png
Night bb09ac490ebe36735fe57504b8ffa7431f8f8e57a8dd067f4b1683730d2d3250 night/3.png
Pixyll 60ca0ac432e73f09bf106ad64858cb2353a0a58448d22049b170e726049e5167 pixyll/3.png
TABLES
    xcrun swiftc -O tools/table_check.swift -o target/table-check
    target/table-check "$tables" "$frames/grids" "$out/comparison"
    if ((count>=23)); then cp "$frames/build-id" "$out/comparison/build-id"; fi
fi
