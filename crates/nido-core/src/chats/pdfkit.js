// This script runs via macOS's JavaScript for Automation. Read only the provided stdin bytes.
ObjC.import('Foundation');
ObjC.import('PDFKit');

function run() {
  var bytes = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
  var document = $.PDFDocument.alloc.initWithData(bytes);
  if (!document || document.isNil() || document.isLocked) return '[]';
  if (document.pageCount > 250) return 'null';
  var sections = [];
  var characters = 0;
  for (var index = 0; index < document.pageCount; index++) {
    var text = ObjC.unwrap(document.pageAtIndex(index).string);
    if (!text || !text.trim()) continue;
    characters += text.length;
    if (characters > 256 * 1024) return 'null';
    sections.push({ page: index + 1, text: text });
  }
  return JSON.stringify(sections);
}
