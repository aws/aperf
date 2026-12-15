// Images are inlined into the bundle as data URLs (asset/inline in webpack.config.js)
declare module "*.png" {
  const dataUrl: string;
  export default dataUrl;
}
