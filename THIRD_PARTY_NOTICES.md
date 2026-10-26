# Referências de padrões e layouts

Motor Rust/Win32 escrito para este projeto; não incorpora memflow ou o executável cs2-dumper.
Assinaturas de bytes e descrições dos layouts iniciais adaptadas de:
https://github.com/a2x/cs2-dumper/blob/main/src/analysis/offsets.rs
https://github.com/a2x/cs2-dumper/blob/main/src/source2/schema_system/schema_class_info_data.rs
https://github.com/a2x/cs2-dumper/blob/main/src/source2/schema_system/schema_class_field_data.rs
Referência consultada em 14/10/2026; não é consultada pelo executável.

MIT License

Copyright (c) 2024 a2x

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.


Atualizacao 18/10/2026: assinatura de sensibilidade e layout de referencia
0x58 consultados em src/analysis/offsets.rs do a2x/cs2-dumper. Nomes de
classe/campo de tiros e sondas de punch pesquisados pelo schema local;
referencia auxiliar: https://github.com/sezzyaep/CS2-OFFSETS/blob/main/client_dll.cs.
Nenhum endereco pronto dessas referencias e importado. O layout 0x58 e
identificado como referencia, com amostra plausivel e sem aprovacao automatica.
