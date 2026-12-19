      *> The Mandelbrot set in fixed-point decimal arithmetic.
      *> COBOL has no floating point here: every value below is a
      *> scaled decimal with an exact PICTURE.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. MANDEL.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 ROW-N       PIC 99.
       01 COL-N       PIC 99.
       01 CX          PIC S9V9(6).
       01 CY          PIC S9V9(6).
       01 ZX          PIC S9(3)V9(6).
       01 ZY          PIC S9(3)V9(6).
       01 ZX2         PIC S9(3)V9(6).
       01 ZY2         PIC S9(3)V9(6).
       01 ITER        PIC 99.
       01 CANVAS      PIC X(64).
       01 SHADES      PIC X(10) VALUE " .:-=+*#%@".
       01 SHADE-IX    PIC 99.
       PROCEDURE DIVISION.
           PERFORM VARYING ROW-N FROM 0 BY 1 UNTIL ROW-N > 22
               MOVE SPACES TO CANVAS
               COMPUTE CY = -1.1 + ROW-N * 0.1
               PERFORM VARYING COL-N FROM 1 BY 1 UNTIL COL-N > 64
                   COMPUTE CX = -2.1 + (COL-N - 1) * 0.045
                   MOVE 0 TO ZX ZY ZX2 ZY2 ITER
                   PERFORM UNTIL ITER >= 30 OR ZX2 + ZY2 > 4
                       COMPUTE ZY = 2 * ZX * ZY + CY
                       COMPUTE ZX = ZX2 - ZY2 + CX
                       COMPUTE ZX2 = ZX * ZX
                       COMPUTE ZY2 = ZY * ZY
                       ADD 1 TO ITER
                   END-PERFORM
                   IF ITER >= 30
                       MOVE "@" TO CANVAS(COL-N:1)
                   ELSE
                       COMPUTE SHADE-IX = ITER / 3 + 1
                       MOVE SHADES(SHADE-IX:1) TO CANVAS(COL-N:1)
                   END-IF
               END-PERFORM
               DISPLAY CANVAS
           END-PERFORM
           STOP RUN.
