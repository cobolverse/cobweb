      *> fails: output
       IDENTIFICATION DIVISION.
       PROGRAM-ID. BANNER.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 ROW-COUNT      PIC 9  VALUE 3.
       PROCEDURE DIVISION.
       MAIN-LINE.
           PERFORM PRINT-RULE
           PERFORM PRINT-ROW 3 TIMES
           PERFORM PRINT-RULE
           STOP RUN.
       PRINT-RULE.
           DISPLAY "+----------+".
       PRINT-ROW.
           DISPLAY "|  COBOL   |".
