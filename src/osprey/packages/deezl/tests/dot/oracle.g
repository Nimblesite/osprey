BEG_G { string a; }
N { printf("N %s", $.name); a = fstAttr($G,"N"); while (a != "") { if (aget($,a) != "") printf("\t%s=%s", a, aget($,a)); a = nxtAttr($G,"N",a); } printf("\001"); }
E { printf("E %s%s%s", $.tail.name, isDirect($G)?"->":"--", $.head.name); a = fstAttr($G,"E"); while (a != "") { if (aget($,a) != "") printf("\t%s=%s", a, aget($,a)); a = nxtAttr($G,"E",a); } printf("\001"); }
