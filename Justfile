# 编译轻量 WASM 并生成可供本地联调的 JS、WASM 和类型声明
wasm-lite:
    node scripts/build-wasm-lite.mjs

# 生成 package.json、复制许可证并校验包内容
package-lite:
    node scripts/build-wasm-lite.mjs --package

# 打包为版本化 tgz 供发布或本地安装
release-lite:
    node scripts/build-wasm-lite.mjs --release
