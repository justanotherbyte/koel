module iobuf (
  inout IO,
  input I,
  input T,
  output O
);
  assign IO = T ? 1'bz : I;
  assign O = IO;
endmodule
