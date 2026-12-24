ObjC.import('Foundation');
ObjC.import('PDFKit');

function run(argv) {
  var path = argv[0];
  try {
    var url = $.NSURL.fileURLWithPath(path);
    var doc = $.PDFDocument.alloc.initWithURL(url);
    if (!doc || doc.isNil()) return JSON.stringify({error: 'unreadable'});
    if (doc.isLocked) return JSON.stringify({error: 'locked'});
    var pages = [];
    var count = doc.pageCount;
    for (var i = 0; i < count; i++) {
      var page = doc.pageAtIndex(i);
      var text = '';
      if (page) {
        var value = page.string;
        if (value && !value.isNil()) text = ObjC.unwrap(value);
      }
      pages.push(text || '');
    }
    return JSON.stringify({pages: pages});
  } catch (err) {
    return JSON.stringify({error: 'unreadable'});
  }
}
