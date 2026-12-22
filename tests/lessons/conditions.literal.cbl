      *> fails: rule
       IDENTIFICATION DIVISION.
       PROGRAM-ID. ORDERS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 ORDER-STATUS   PIC X  VALUE "S".
          88 IS-SHIPPED  VALUE "S".
          88 IS-OPEN     VALUES "N" "P" "H".
       PROCEDURE DIVISION.
           IF ORDER-STATUS = "S"
               DISPLAY "ON ITS WAY"
           ELSE
               IF IS-OPEN
                   DISPLAY "STILL HERE"
               ELSE
                   DISPLAY "UNKNOWN STATUS"
               END-IF
           END-IF
           STOP RUN.
