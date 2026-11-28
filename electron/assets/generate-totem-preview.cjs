const { makePreviewTransparent } = require('./totemTexture.cjs');

const result = makePreviewTransparent();
console.log('transparent preview', result.preview);
console.log('item template', result.item);
